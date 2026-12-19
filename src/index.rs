//! Index des fichiers d'un dossier : métadonnées, blocs, version vectors, et scan du disque.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

mod checkpoint;

pub const BLOCK_SIZE: usize = 128 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Vector(pub BTreeMap<u64, u64>);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Cmp {
    Equal,
    Greater,
    Less,
    Concurrent,
}

impl Vector {
    pub fn bump(&self, me: u64) -> Vector {
        let mut v = self.clone();
        *v.0.entry(me).or_insert(0) += 1;
        v
    }

    pub fn merge(&self, other: &Vector) -> Vector {
        let mut v = self.clone();
        for (k, c) in &other.0 {
            let e = v.0.entry(*k).or_insert(0);
            *e = (*e).max(*c);
        }
        v
    }

    pub fn compare(&self, other: &Vector) -> Cmp {
        let (mut gt, mut lt) = (false, false);
        for k in self.0.keys().chain(other.0.keys()) {
            let a = self.0.get(k).copied().unwrap_or(0);
            let b = other.0.get(k).copied().unwrap_or(0);
            gt |= a > b;
            lt |= a < b;
        }
        match (gt, lt) {
            (false, false) => Cmp::Equal,
            (true, false) => Cmp::Greater,
            (false, true) => Cmp::Less,
            (true, true) => Cmp::Concurrent,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub hash: [u8; 32],
    pub size: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FileInfo {
    /// Chemin relatif, séparé par `/`.
    pub path: String,
    pub size: u64,
    /// Date de modification en nanosecondes depuis l'epoch.
    pub mtime: i64,
    pub deleted: bool,
    pub hash: [u8; 32],
    pub blocks: Vec<Block>,
    pub version: Vector,
    pub modified_by: u64,
}

impl FileInfo {
    pub fn same_content(&self, other: &FileInfo) -> bool {
        if self.deleted || other.deleted {
            return self.deleted && other.deleted;
        }
        self.size == other.size && self.hash == other.hash
    }

    fn tombstone(&self, me: u64) -> FileInfo {
        FileInfo {
            path: self.path.clone(),
            size: 0,
            mtime: now_ns(),
            deleted: true,
            hash: [0; 32],
            blocks: vec![],
            version: self.version.bump(me),
            modified_by: me,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Index {
    pub files: BTreeMap<String, FileInfo>,
}

impl Index {
    pub fn load(path: &Path) -> Index {
        fs::read(path)
            .ok()
            .and_then(|b| postcard::from_bytes(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("tmp");
        let mut out = File::create(&tmp)?;
        out.write_all(&postcard::to_stdvec(self)?)?;
        out.sync_data()?;
        drop(out);
        fs::rename(tmp, path)?;
        Ok(())
    }

    /// (nombre de fichiers, octets) hors fichiers supprimés.
    pub fn stats(&self) -> (u64, u64) {
        self.files
            .values()
            .filter(|f| !f.deleted)
            .fold((0, 0), |(n, b), f| (n + 1, b + f.size))
    }
}

pub fn now_ns() -> i64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

pub fn mtime_ns(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

/// Refuse les chemins absolus, `..` et autres tentatives de sortir du dossier.
pub fn valid_rel_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains('\0')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

pub fn fs_path(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
    }
    p
}

pub fn tmp_path(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    path.with_file_name(format!(".{name}.syncfiles.tmp"))
}

/// Supprime les dossiers parents devenus vides, sans remonter au-delà de `root`.
pub fn remove_empty_parents(root: &Path, path: &Path) {
    let mut dir = path.parent();
    while let Some(d) = dir {
        if d == root || !d.starts_with(root) || fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

fn rel_of(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    let s = parts?.join("/");
    (!s.is_empty()).then_some(s)
}

pub struct Ignore {
    patterns: Vec<glob::Pattern>,
}

const DEFAULT_IGNORES: &[&str] = &[
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
    "*.syncfiles.tmp",
    ".syncignore",
    "~$*",
    ".~lock.*#",
];

impl Ignore {
    pub fn load(root: &Path) -> Self {
        let mut lines: Vec<String> = DEFAULT_IGNORES.iter().map(|s| s.to_string()).collect();
        if let Ok(text) = fs::read_to_string(root.join(".syncignore")) {
            lines.extend(
                text.lines()
                    .map(|l| l.trim().trim_end_matches('/').to_string())
                    .filter(|l| !l.is_empty() && !l.starts_with('#')),
            );
        }
        Self { patterns: lines.iter().filter_map(|l| glob::Pattern::new(l).ok()).collect() }
    }

    pub fn matches(&self, rel: &str) -> bool {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        self.patterns.iter().any(|p| p.matches(name) || p.matches(rel))
    }
}

type Fingerprint = ([u8; 32], Vec<Block>);

pub fn hash_file(path: &Path) -> io::Result<Fingerprint> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    fingerprint(file, meta.len(), mtime_ns(&meta), &mut vec![0; BLOCK_SIZE])
}

fn fingerprint(mut file: File, size: u64, mtime: i64, buf: &mut [u8]) -> io::Result<Fingerprint> {
    let mut whole = blake3::Hasher::new();
    let mut blocks = Vec::new();
    let mut left = size;
    while left > 0 {
        let n = left.min(BLOCK_SIZE as u64) as usize;
        file.read_exact(&mut buf[..n])?;
        if size > BLOCK_SIZE as u64 {
            whole.update(&buf[..n]);
        }
        blocks.push(Block { hash: *blake3::hash(&buf[..n]).as_bytes(), size: n as u32 });
        left -= n as u64;
    }
    let end = file.metadata()?;
    if end.len() != size || mtime_ns(&end) != mtime {
        return Err(io::Error::other("fichier modifié pendant la lecture"));
    }
    let hash = match blocks.as_slice() {
        [single] => single.hash,
        _ => *whole.finalize().as_bytes(),
    };
    Ok((hash, blocks))
}

struct Job {
    path: PathBuf,
    rel: String,
    size: u64,
    mtime: i64,
}

impl Job {
    fn read(self, buf: &mut [u8]) -> (Self, io::Result<Fingerprint>) {
        let result = File::open(&self.path).and_then(|f| fingerprint(f, self.size, self.mtime, buf));
        (self, result)
    }
}

/// Parcourt le dossier et renvoie les entrées nouvelles, modifiées ou supprimées.
pub fn scan(root: &Path, prev: &Index, me: u64) -> Result<Vec<FileInfo>> {
    scan_with_progress(root, prev, me, None, |_| {})
}

/// Signale la taille de chaque fichier parcouru, y compris les entrées réutilisées.
pub(crate) fn scan_with_progress(
    root: &Path,
    prev: &Index,
    me: u64,
    checkpoint: Option<&Path>,
    mut visited: impl FnMut(u64),
) -> Result<Vec<FileInfo>> {
    if !root.is_dir() {
        bail!("Dossier introuvable : {}", root.display());
    }
    let mut journal = checkpoint.and_then(|path| match checkpoint::Journal::open(path, root) {
        Ok(j) => Some(j),
        Err(e) => {
            tracing::warn!("reprise d'analyse indisponible : {e}");
            None
        }
    });
    let ignore = Ignore::load(root);
    let mut seen = HashSet::new();
    let mut changed = Vec::new();
    let mut walk_errors = false;
    let mut read_errors = false;
    let mut resumed = 0u64;

    std::thread::scope(|scope| -> Result<()> {
        // Au plus 16 lectures en vol, résultats inclus. Un seul lecteur pour les gros
        // fichiers afin de conserver les accès séquentiels des disques mécaniques.
        const MAX_PENDING: usize = 16;
        let (send, jobs) = crossbeam_channel::bounded::<Job>(MAX_PENDING);
        let (results, done) = crossbeam_channel::bounded::<(Job, io::Result<Fingerprint>)>(MAX_PENDING);
        let mut worker_tx = Some(results);
        let mut pending = 0;
        let mut buf = Vec::new();
        let mut accept = |(job, result): (Job, io::Result<Fingerprint>), cached: bool,
                          journal: &mut Option<checkpoint::Journal<'_>>, visit: &mut dyn FnMut(u64)| {
            let Ok((hash, blocks)) = result else {
                read_errors = true;
                return;
            };
            let version = prev.files.get(&job.rel).map(|p| p.version.clone()).unwrap_or_default().bump(me);
            let info = FileInfo { path: job.rel, size: job.size, mtime: job.mtime, deleted: false, hash, blocks, version, modified_by: me };
            if cached {
                resumed += 1;
            } else if let Some(j) = journal {
                if let Err(e) = j.record(&info) {
                    tracing::warn!("sauvegarde progressive indisponible : {e}");
                    *journal = None;
                }
            }
            visit(info.size);
            changed.push(info);
        };

        let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
            e.depth() == 0 || !e.file_type().is_dir() || rel_of(root, e.path()).is_some_and(|r| !ignore.matches(&r))
        });
        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => {
                    walk_errors = true;
                    continue;
                }
            };
            if !entry.file_type().is_file() { continue; }
            let Some(rel) = rel_of(root, entry.path()) else { continue };
            if ignore.matches(&rel) { continue; }
            let Ok(meta) = entry.metadata() else {
                walk_errors = true;
                continue;
            };
            let (size, mtime) = (meta.len(), mtime_ns(&meta));
            if let Some((key, p)) = prev.files.get_key_value(&rel) {
                seen.insert(key.as_str());
                if !p.deleted && p.size == size && p.mtime == mtime {
                    visited(size);
                    continue;
                }
            }
            let job = Job { path: entry.into_path(), rel, size, mtime };
            if let Some(saved) = journal.as_mut().and_then(|j| j.take(&job.rel, size, mtime)) {
                accept((job, Ok(saved)), true, &mut journal, &mut visited);
                continue;
            }
            let small = size <= BLOCK_SIZE as u64;
            while pending > 0 && (!small || pending >= MAX_PENDING) {
                accept(done.recv()?, false, &mut journal, &mut visited);
                pending -= 1;
            }
            if small {
                if let Some(tx) = worker_tx.take() {
                    for _ in 0..4 {
                        let rx = jobs.clone();
                        let tx = tx.clone();
                        scope.spawn(move || {
                            let mut scratch = vec![0; BLOCK_SIZE];
                            for job in rx {
                                if tx.send(job.read(&mut scratch)).is_err() { break; }
                            }
                        });
                    }
                }
                send.send(job).map_err(|_| anyhow::anyhow!("lecteurs indisponibles"))?;
                pending += 1;
            } else {
                buf.resize(BLOCK_SIZE, 0);
                accept(job.read(&mut buf), false, &mut journal, &mut visited);
            }
        }
        drop(send);
        for _ in 0..pending {
            accept(done.recv()?, false, &mut journal, &mut visited);
        }
        Ok(())
    })?;
    if let Some(j) = &mut journal {
        if let Err(e) = j.flush() {
            tracing::warn!("sauvegarde progressive indisponible : {e}");
        }
    }
    if resumed != 0 {
        tracing::info!("reprise de l'analyse : {resumed} empreintes réutilisées");
    }

    // En cas d'erreur de lecture, on ne déduit aucune suppression : mieux vaut
    // ne rien faire que propager l'effacement de fichiers simplement illisibles.
    if !walk_errors && !read_errors {
        for (path, p) in &prev.files {
            if !p.deleted && !seen.contains(path.as_str()) && !ignore.matches(path) {
                changed.push(p.tombstone(me));
            }
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_compare() {
        let a = Vector::default().bump(1);
        let b = a.bump(2);
        assert_eq!(a.compare(&b), Cmp::Less);
        assert_eq!(b.compare(&a), Cmp::Greater);
        let c = a.bump(1);
        assert_eq!(b.compare(&c), Cmp::Concurrent);
        let m = b.merge(&c);
        assert_eq!(m.compare(&b), Cmp::Greater);
        assert_eq!(m.compare(&c), Cmp::Greater);
        assert_eq!(a.compare(&a.clone()), Cmp::Equal);
    }

    #[test]
    fn rel_paths() {
        assert!(valid_rel_path("a/b.txt"));
        assert!(!valid_rel_path("../a"));
        assert!(!valid_rel_path("/etc/passwd"));
        assert!(!valid_rel_path("a//b"));
    }

    #[test]
    fn scan_progress_counts_existing_and_new_files_once() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "abc").unwrap();
        let initial = scan(dir.path(), &Index::default(), 7).unwrap();
        let prev = Index { files: initial.into_iter().map(|f| (f.path.clone(), f)).collect() };
        fs::write(dir.path().join("b"), "hello").unwrap();
        fs::write(dir.path().join(".DS_Store"), "ignored").unwrap();
        let mut sizes = Vec::new();
        let changed = scan_with_progress(dir.path(), &prev, 7, None, |n| sizes.push(n)).unwrap();
        sizes.sort_unstable();
        assert_eq!(sizes, [3, 5]);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].path, "b");
    }

    #[test]
    fn scan_detects_changes() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/b.txt"), "world").unwrap();
        fs::write(dir.path().join(".DS_Store"), "x").unwrap();

        let mut idx = Index::default();
        let changed = scan(dir.path(), &idx, 7).unwrap();
        assert_eq!(changed.len(), 2);
        for f in changed {
            idx.files.insert(f.path.clone(), f);
        }
        assert!(scan(dir.path(), &idx, 7).unwrap().is_empty());

        fs::remove_file(dir.path().join("a.txt")).unwrap();
        let changed = scan(dir.path(), &idx, 7).unwrap();
        assert_eq!(changed.len(), 1);
        assert!(changed[0].deleted);
    }

    #[test]
    fn hashes_match_the_wire_format_at_block_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let sizes = [0, 1, BLOCK_SIZE - 1, BLOCK_SIZE, BLOCK_SIZE + 1, BLOCK_SIZE * 3];
        for size in sizes {
            let bytes: Vec<_> = (0..size).map(|i| (i % 251) as u8).collect();
            fs::write(dir.path().join(size.to_string()), bytes).unwrap();
        }
        let files = scan(dir.path(), &Index::default(), 1).unwrap();
        assert_eq!(files.len(), sizes.len());
        for f in files {
            let bytes = fs::read(dir.path().join(&f.path)).unwrap();
            assert_eq!(f.hash, *blake3::hash(&bytes).as_bytes());
            assert_eq!(f.blocks.len(), bytes.chunks(BLOCK_SIZE).len());
            for (b, data) in f.blocks.iter().zip(bytes.chunks(BLOCK_SIZE)) {
                assert_eq!(b.size as usize, data.len());
                assert_eq!(b.hash, *blake3::hash(data).as_bytes());
            }
        }
    }

    #[test]
    fn checkpoint_survives_interruption_without_publishing_partial_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("data");
        let checkpoint = dir.path().join("index.scan-v1");
        let index = dir.path().join("index.bin");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("original"), "old").unwrap();
        let prev = Index { files: scan(&root, &Index::default(), 7).unwrap().into_iter()
            .map(|f| (f.path.clone(), f)).collect() };
        prev.save(&index).unwrap();
        for n in 0..530 {
            fs::write(root.join(n.to_string()), "test").unwrap();
        }
        let interrupted = std::panic::catch_unwind(|| {
            let mut n = 0;
            let _ = scan_with_progress(&root, &prev, 7, Some(&checkpoint), |_| {
                n += 1;
                if n == 520 { panic!("interruption simulée"); }
            });
        });
        assert!(interrupted.is_err());
        assert!(checkpoint.metadata().unwrap().len() > 0);
        assert_eq!(Index::load(&index).stats(), (1, 3));
        fs::remove_file(root.join("2")).unwrap();
        fs::write(root.join("1"), "new size").unwrap();
        fs::write(root.join(".syncignore"), "3\n").unwrap();
        let mut count = 0;
        let files = scan_with_progress(&root, &prev, 42, Some(&checkpoint), |_| count += 1).unwrap();
        assert_eq!(count, 529);
        assert_eq!(files.len(), 528);
        assert!(files.iter().all(|f| !f.deleted && f.path != "2" && f.path != "3"));
        assert!(files.iter().all(|f| f.version == Vector::default().bump(42) && f.modified_by == 42));
        assert_eq!(files.iter().find(|f| f.path == "1").unwrap().hash, *blake3::hash(b"new size").as_bytes());
    }

    #[test]
    fn replay_keeps_valid_prefix_and_rejects_another_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("data");
        let path = dir.path().join("index.scan-v1");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a"), "hello").unwrap();
        let a = scan(&root, &Index::default(), 7).unwrap().pop().unwrap();
        let mut b = a.clone();
        b.path = "b".into();
        {
            let mut j = checkpoint::Journal::open(&path, &root).unwrap();
            for entry in [&a, &b] {
                j.record(entry).unwrap();
                j.flush().unwrap();
            }
        }
        let data = fs::read(&path).unwrap();
        for truncated in [true, false] {
            let mut bad = data.clone();
            if truncated { bad.pop(); } else { *bad.last_mut().unwrap() ^= 1; }
            fs::write(&path, bad).unwrap();
            let mut j = checkpoint::Journal::open(&path, &root).unwrap();
            assert_eq!(j.take("a", a.size, a.mtime), Some((a.hash, a.blocks.clone())));
            assert!(j.take("b", b.size, b.mtime).is_none());
            j.record(&b).unwrap();
            j.flush().unwrap();
            drop(j);
            assert_eq!(fs::read(&path).unwrap(), data);
        }
        let mut j = checkpoint::Journal::open(&path, &root).unwrap();
        assert!(j.take("a", a.size, a.mtime + 1).is_none());
        assert!(j.take("b", b.size + 1, b.mtime).is_none());
        let mut other = checkpoint::Journal::open(&path, dir.path()).unwrap();
        assert!(other.take("a", a.size, a.mtime).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn read_failure_in_parallel_scan_prevents_deletions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("gone"), "old").unwrap();
        let prev = Index { files: scan(root, &Index::default(), 7).unwrap().into_iter()
            .map(|f| (f.path.clone(), f)).collect() };
        fs::remove_file(root.join("gone")).unwrap();
        use std::os::windows::fs::OpenOptionsExt;
        fs::write(root.join("locked"), "in use").unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(root.join("locked")).unwrap();
        assert!(scan(root, &prev, 7).unwrap().is_empty());
        drop(lock);
        let all = scan(root, &prev, 7).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|f| f.deleted && f.path == "gone"));
    }
}
