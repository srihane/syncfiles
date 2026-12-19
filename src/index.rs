//! Index des fichiers d'un dossier : métadonnées, blocs, version vectors, et scan du disque.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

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
        fs::write(&tmp, postcard::to_stdvec(self)?)?;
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

fn read_full(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

pub fn hash_file(path: &Path) -> io::Result<([u8; 32], Vec<Block>)> {
    let mut f = File::open(path)?;
    let mut buf = vec![0u8; BLOCK_SIZE];
    let mut whole = blake3::Hasher::new();
    let mut blocks = Vec::new();
    loop {
        let n = read_full(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        whole.update(&buf[..n]);
        blocks.push(Block { hash: *blake3::hash(&buf[..n]).as_bytes(), size: n as u32 });
        if n < BLOCK_SIZE {
            break;
        }
    }
    Ok((*whole.finalize().as_bytes(), blocks))
}

/// Parcourt le dossier et renvoie les entrées nouvelles, modifiées ou supprimées.
pub fn scan(root: &Path, prev: &Index, me: u64) -> Result<Vec<FileInfo>> {
    scan_with_progress(root, prev, me, |_| {})
}

/// Signale la taille de chaque fichier parcouru, y compris les entrées réutilisées.
pub(crate) fn scan_with_progress(
    root: &Path,
    prev: &Index,
    me: u64,
    mut visited: impl FnMut(u64),
) -> Result<Vec<FileInfo>> {
    if !root.is_dir() {
        bail!("Dossier introuvable : {}", root.display());
    }
    let ignore = Ignore::load(root);
    let mut seen = HashSet::new();
    let mut changed = Vec::new();
    let mut walk_errors = false;

    let walker = WalkDir::new(root).follow_links(false).into_iter().filter_entry(|e| {
        e.depth() == 0 || rel_of(root, e.path()).map_or(false, |r| !ignore.matches(&r))
    });
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                walk_errors = true;
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let Some(rel) = rel_of(root, entry.path()) else { continue };
        let Ok(meta) = entry.metadata() else {
            walk_errors = true;
            continue;
        };
        let (size, mtime) = (meta.len(), mtime_ns(&meta));
        seen.insert(rel.clone());
        if let Some(p) = prev.files.get(&rel) {
            if !p.deleted && p.size == size && p.mtime == mtime {
                visited(size);
                continue;
            }
        }
        let Ok((hash, blocks)) = hash_file(entry.path()) else {
            walk_errors = true;
            continue;
        };
        let version = prev.files.get(&rel).map(|p| p.version.clone()).unwrap_or_default().bump(me);
        changed.push(FileInfo { path: rel, size, mtime, deleted: false, hash, blocks, version, modified_by: me });
        visited(size);
    }

    // En cas d'erreur de lecture, on ne déduit aucune suppression : mieux vaut
    // ne rien faire que propager l'effacement de fichiers simplement illisibles.
    if !walk_errors {
        for (path, p) in &prev.files {
            if !p.deleted && !seen.contains(path) && !ignore.matches(path) {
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
        let changed = scan_with_progress(dir.path(), &prev, 7, |n| sizes.push(n)).unwrap();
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
}
