//! Points de restauration d'un dossier : un manifeste (liste des fichiers) par point,
//! et le contenu stocké par blocs dédupliqués, pour pouvoir rembobiner le dossier.
//!
//! Disposition : `<home>/snapshots/<dossier>/manifests/<id>.{bin,json}` et
//! `<home>/snapshots/<dossier>/blocks/<2 hex>/<hash>`. Un bloc commun à plusieurs points
//! (ou à plusieurs fichiers) n'est stocké qu'une fois.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::index::{self, fs_path, hash_file, remove_empty_parents, tmp_path, Block, FileInfo, BLOCK_SIZE};

/// Type de point : automatique (quotidien), manuel, ou créé juste avant une restauration.
pub const AUTO: &str = "auto";
pub const MANUAL: &str = "manual";
pub const BEFORE_RESTORE: &str = "before-restore";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Summary {
    pub id: String,
    /// Secondes depuis l'epoch.
    pub time: i64,
    pub kind: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapFile {
    pub size: u64,
    pub mtime: i64,
    pub hash: [u8; 32],
    pub blocks: Vec<Block>,
}

#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub summary: Summary,
    pub files: BTreeMap<String, SnapFile>,
}

/// Différences entre un point et l'état actuel du dossier.
#[derive(Serialize, Default, Debug)]
pub struct Diff {
    /// Absents aujourd'hui : seront recréés.
    pub restore: Vec<String>,
    /// Présents mais différents : seront remplacés.
    pub replace: Vec<String>,
    /// Absents du point : seront supprimés.
    pub delete: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct RestoreReport {
    pub written: u64,
    pub deleted: u64,
}

pub struct Store {
    dir: PathBuf,
}

fn hex(h: &[u8; 32]) -> String {
    blake3::Hash::from(*h).to_hex().to_string()
}

fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(tmp, path)
}

impl Store {
    pub fn new(home: &Path, folder_id: &str) -> Self {
        Self { dir: home.join("snapshots").join(folder_id) }
    }

    fn manifests(&self) -> PathBuf {
        self.dir.join("manifests")
    }

    fn block_path(&self, h: &[u8; 32]) -> PathBuf {
        let name = hex(h);
        self.dir.join("blocks").join(&name[..2]).join(name)
    }

    fn put_block(&self, h: &[u8; 32], data: &[u8]) -> io::Result<()> {
        let path = self.block_path(h);
        if path.exists() {
            return Ok(());
        }
        fs::create_dir_all(path.parent().unwrap())?;
        write_atomic(&path, data)
    }

    fn get_block(&self, b: &Block) -> Result<Vec<u8>> {
        let data = fs::read(self.block_path(&b.hash)).context("bloc de sauvegarde manquant")?;
        if blake3::hash(&data).as_bytes() != &b.hash {
            bail!("bloc de sauvegarde corrompu");
        }
        Ok(data)
    }

    /// Copie dans le stockage les blocs du fichier qui n'y sont pas encore.
    /// `false` si le fichier ne correspond plus aux blocs annoncés (modifié entre-temps).
    fn store_file_blocks(&self, path: &Path, blocks: &[Block]) -> io::Result<bool> {
        let mut file: Option<File> = None;
        let mut buf = vec![0u8; BLOCK_SIZE];
        for (i, b) in blocks.iter().enumerate() {
            if self.block_path(&b.hash).exists() {
                continue;
            }
            let f = match file.as_mut() {
                Some(f) => f,
                None => file.insert(File::open(path)?),
            };
            f.seek(SeekFrom::Start((i * BLOCK_SIZE) as u64))?;
            let data = &mut buf[..b.size as usize];
            f.read_exact(data)?;
            if blake3::hash(data).as_bytes() != &b.hash {
                return Ok(false);
            }
            self.put_block(&b.hash, data)?;
        }
        Ok(true)
    }

    /// Liste des points, du plus récent au plus ancien.
    pub fn list(&self) -> Vec<Summary> {
        let mut out: Vec<Summary> = fs::read_dir(self.manifests())
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| serde_json::from_slice(&fs::read(e.path()).ok()?).ok())
            .collect();
        out.sort_by(|a, b| b.id.cmp(&a.id));
        out
    }

    pub fn load(&self, id: &str) -> Result<Manifest> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            bail!("Version inconnue");
        }
        let data = fs::read(self.manifests().join(format!("{id}.bin"))).map_err(|_| anyhow!("Version inconnue : {id}"))?;
        Ok(postcard::from_bytes(&data)?)
    }

    /// Crée un point à partir de l'état actuel du dossier (`files` : entrées non supprimées).
    /// Pour un point automatique identique au précédent, ne crée rien et renvoie `None`.
    pub fn create(&self, root: &Path, files: &[FileInfo], kind: &str) -> Result<Option<Summary>> {
        let mut out = BTreeMap::new();
        for f in files.iter().filter(|f| !f.deleted) {
            let path = fs_path(root, &f.path);
            let mut entry = SnapFile { size: f.size, mtime: f.mtime, hash: f.hash, blocks: f.blocks.clone() };
            if !self.store_file_blocks(&path, &entry.blocks).unwrap_or(false) {
                // Le fichier a changé depuis la dernière analyse : on le relit entièrement.
                let Ok(meta) = fs::metadata(&path) else { continue };
                let Ok((hash, blocks)) = hash_file(&path) else { continue };
                entry = SnapFile { size: meta.len(), mtime: index::mtime_ns(&meta), hash, blocks };
                if !self.store_file_blocks(&path, &entry.blocks).unwrap_or(false) {
                    continue;
                }
            }
            out.insert(f.path.clone(), entry);
        }

        if kind == AUTO {
            if let Some(last) = self.list().first() {
                if self.load(&last.id).is_ok_and(|m| m.files == out) {
                    return Ok(None);
                }
            }
        }

        let now = chrono::Local::now();
        let mut id = now.format("%Y%m%d-%H%M%S").to_string();
        if self.manifests().join(format!("{id}.bin")).exists() {
            id.push_str("-2");
        }
        let summary = Summary {
            id: id.clone(),
            time: now.timestamp(),
            kind: kind.into(),
            files: out.len() as u64,
            bytes: out.values().map(|f| f.size).sum(),
        };
        fs::create_dir_all(self.manifests())?;
        write_atomic(&self.manifests().join(format!("{id}.bin")), &postcard::to_stdvec(&Manifest { summary: summary.clone(), files: out })?)?;
        write_atomic(&self.manifests().join(format!("{id}.json")), &serde_json::to_vec(&summary)?)?;
        Ok(Some(summary))
    }

    /// Supprime les points plus vieux que `keep_days` (en gardant toujours le plus récent),
    /// puis les blocs que plus aucun point n'utilise.
    pub fn prune(&self, keep_days: u32) -> Result<()> {
        let list = self.list();
        let limit = chrono::Utc::now().timestamp() - i64::from(keep_days) * 86_400;
        for s in list.iter().skip(1).filter(|s| s.time < limit) {
            let _ = fs::remove_file(self.manifests().join(format!("{}.bin", s.id)));
            let _ = fs::remove_file(self.manifests().join(format!("{}.json", s.id)));
        }
        let mut used = HashSet::new();
        for s in self.list() {
            for f in self.load(&s.id)?.files.into_values() {
                used.extend(f.blocks.iter().map(|b| hex(&b.hash)));
            }
        }
        for e in WalkDir::new(self.dir.join("blocks")).into_iter().filter_map(|e| e.ok()) {
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_file() && name.len() == 64 && !used.contains(name.as_ref()) {
                let _ = fs::remove_file(e.path());
            }
        }
        Ok(())
    }

    /// Espace disque occupé par les points de ce dossier.
    pub fn disk_usage(&self) -> u64 {
        WalkDir::new(&self.dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| e.metadata().ok())
            .map(|m| m.len())
            .sum()
    }

    pub fn delete_all(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }

    /// Remet le dossier exactement dans l'état du point `m`.
    /// `current` : état actuel du disque (entrées non supprimées, hashs à jour).
    pub fn restore(&self, m: &Manifest, root: &Path, current: &[FileInfo]) -> Result<RestoreReport> {
        // On vérifie d'abord que tout le contenu nécessaire est disponible.
        for f in m.files.values() {
            for b in &f.blocks {
                if !self.block_path(&b.hash).exists() {
                    bail!("Cette version est incomplète (blocs manquants) : restauration annulée");
                }
            }
        }
        let cur: HashMap<&str, &FileInfo> = current.iter().filter(|f| !f.deleted).map(|f| (f.path.as_str(), f)).collect();
        let mut report = RestoreReport { written: 0, deleted: 0 };

        for (rel, f) in &m.files {
            if cur.get(rel.as_str()).is_some_and(|c| c.size == f.size && c.hash == f.hash) {
                continue;
            }
            let path = fs_path(root, rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let tmp = tmp_path(&path);
            let result = (|| -> Result<()> {
                let mut out = File::create(&tmp)?;
                for b in &f.blocks {
                    out.write_all(&self.get_block(b)?)?;
                }
                out.sync_all()?;
                drop(out);
                let mtime = filetime::FileTime::from_unix_time(f.mtime.div_euclid(1_000_000_000), f.mtime.rem_euclid(1_000_000_000) as u32);
                filetime::set_file_mtime(&tmp, mtime)?;
                fs::rename(&tmp, &path)?;
                Ok(())
            })();
            if let Err(e) = result {
                let _ = fs::remove_file(&tmp);
                return Err(e.context(format!("restauration de {rel}")));
            }
            report.written += 1;
        }

        for rel in cur.keys().filter(|p| !m.files.contains_key(**p)) {
            let path = fs_path(root, rel);
            if path.exists() {
                fs::remove_file(&path).with_context(|| format!("suppression de {rel}"))?;
                remove_empty_parents(root, &path);
                report.deleted += 1;
            }
        }
        Ok(report)
    }
}

pub fn diff(m: &Manifest, current: &[FileInfo]) -> Diff {
    let cur: HashMap<&str, &FileInfo> = current.iter().filter(|f| !f.deleted).map(|f| (f.path.as_str(), f)).collect();
    let mut d = Diff::default();
    for (rel, f) in &m.files {
        match cur.get(rel.as_str()) {
            None => d.restore.push(rel.clone()),
            Some(c) if c.size != f.size || c.hash != f.hash => d.replace.push(rel.clone()),
            _ => {}
        }
    }
    d.delete = cur.keys().filter(|p| !m.files.contains_key(**p)).map(|p| p.to_string()).collect();
    d.delete.sort();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{scan, Index};

    fn state(root: &Path) -> Vec<FileInfo> {
        scan(root, &Index::default(), 1).unwrap()
    }

    #[test]
    fn snapshot_then_rollback() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("dossier");
        fs::create_dir_all(root.join("sous")).unwrap();
        fs::write(root.join("a.txt"), "version 1").unwrap();
        let big: Vec<u8> = (0..400_000u32).map(|i| (i % 253) as u8).collect();
        fs::write(root.join("sous/gros.bin"), &big).unwrap();

        let store = Store::new(tmp.path(), "f1");
        let s1 = store.create(&root, &state(&root), MANUAL).unwrap().unwrap();
        assert_eq!(s1.files, 2);
        // Identique au précédent : pas de nouveau point automatique.
        assert!(store.create(&root, &state(&root), AUTO).unwrap().is_none());

        // Dégâts : un fichier corrompu, un supprimé, un nouveau.
        fs::write(root.join("a.txt"), "CORROMPU").unwrap();
        fs::remove_file(root.join("sous/gros.bin")).unwrap();
        fs::write(root.join("intrus.txt"), "x").unwrap();

        let m = store.load(&s1.id).unwrap();
        let d = diff(&m, &state(&root));
        assert_eq!((d.restore.len(), d.replace.len(), d.delete.len()), (1, 1, 1));

        let r = store.restore(&m, &root, &state(&root)).unwrap();
        assert_eq!((r.written, r.deleted), (2, 1));
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"version 1");
        assert_eq!(fs::read(root.join("sous/gros.bin")).unwrap(), big);
        assert!(!root.join("intrus.txt").exists());
        assert!(diff(&m, &state(&root)).restore.is_empty());
    }

    #[test]
    fn prune_keeps_latest_and_needed_blocks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("d");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "un").unwrap();
        let store = Store::new(tmp.path(), "f");
        let s = store.create(&root, &state(&root), MANUAL).unwrap().unwrap();
        store.prune(0).unwrap();
        assert_eq!(store.list().len(), 1);
        let m = store.load(&s.id).unwrap();
        fs::remove_file(root.join("a.txt")).unwrap();
        store.restore(&m, &root, &state(&root)).unwrap();
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"un");
    }
}
