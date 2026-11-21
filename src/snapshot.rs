//! Points de restauration d'un dossier : un manifeste (liste des fichiers) par point,
//! et le contenu stocké par blocs dédupliqués, pour pouvoir rembobiner le dossier.
//!
//! Disposition : `<racine>/<dossier>/manifests/<id>.{bin,json}` et
//! `<racine>/<dossier>/blocks/<2 hex>/<hash>`, où la racine est `<home>/snapshots` par défaut
//! ou l'emplacement choisi pour ce dossier. Un bloc commun à plusieurs points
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

/// Durée pendant laquelle tous les points automatiques (horaires) sont gardés.
pub const HOURLY_HOURS: i64 = 48;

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
        Self::at(home.join("snapshots"), folder_id)
    }

    /// Points du dossier `folder_id` rangés sous `root` (un sous-dossier par dossier synchronisé).
    pub fn at(root: impl Into<PathBuf>, folder_id: &str) -> Self {
        Self { dir: root.into().join(folder_id) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Déplace tous les points vers `dest` (même disque : simple renommage ; sinon copie
    /// vérifiée puis suppression de l'ancien emplacement). En cas d'échec, l'ancien
    /// emplacement reste intact et la copie partielle est effacée.
    pub fn move_to(&self, dest: &Store) -> Result<()> {
        if dest.dir == self.dir {
            return Ok(());
        }
        if dest.dir.exists() && fs::read_dir(&dest.dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
            bail!("{} existe déjà et n'est pas vide", dest.dir.display());
        }
        if !self.dir.exists() {
            return Ok(());
        }
        let parent = dest.dir.parent().unwrap_or(&dest.dir);
        fs::create_dir_all(parent).with_context(|| format!("Impossible de créer {}", parent.display()))?;
        let _ = fs::remove_dir(&dest.dir);
        if fs::rename(&self.dir, &dest.dir).is_ok() {
            return Ok(());
        }
        if let Err(e) = copy_tree(&self.dir, &dest.dir) {
            let _ = fs::remove_dir_all(&dest.dir);
            return Err(e.context(format!("copie vers {}", dest.dir.display())));
        }
        fs::remove_dir_all(&self.dir).with_context(|| format!("Copie faite, mais impossible d'effacer {}", self.dir.display()))?;
        Ok(())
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
        let base = now.format("%Y%m%d-%H%M%S").to_string();
        let mut id = base.clone();
        for n in 2.. {
            if !self.manifests().join(format!("{id}.bin")).exists() {
                break;
            }
            id = format!("{base}-{n}");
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

    /// Fait le ménage. Avec `max_auto` : seuls les `max_auto` points automatiques les plus récents
    /// sont gardés. Sans : ils sont tous gardés pendant `HOURLY_HOURS`, puis un seul par jour (le dernier).
    /// Les points manuels et « avant restauration » ne comptent pas dans le maximum.
    /// Au-delà de `keep_days`, plus rien (sauf le plus récent de tous).
    /// Supprime ensuite les blocs que plus aucun point n'utilise.
    pub fn prune(&self, keep_days: u32, max_auto: Option<u32>) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let limit = now - i64::from(keep_days) * 86_400;
        let hourly = now - HOURLY_HOURS * 3600;
        let mut days = HashSet::new();
        let mut autos = 0u32;
        let mut removed = false;
        for (i, s) in self.list().iter().enumerate() {
            let day = chrono::DateTime::from_timestamp(s.time, 0).map(|t| t.with_timezone(&chrono::Local).date_naive());
            // `list` va du plus récent au plus ancien : le premier point vu pour un jour est le dernier de ce jour.
            let first_of_day = days.insert(day);
            let too_many = if s.kind == AUTO {
                autos += 1;
                match max_auto {
                    Some(max) => autos > max.max(1),
                    None => s.time < hourly && !first_of_day,
                }
            } else {
                false
            };
            let drop = i > 0 && (s.time < limit || too_many);
            if drop {
                let _ = fs::remove_file(self.manifests().join(format!("{}.bin", s.id)));
                let _ = fs::remove_file(self.manifests().join(format!("{}.json", s.id)));
                removed = true;
            }
        }
        if !removed {
            return Ok(());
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

/// Copie `src` dans `dest` (qui ne doit pas exister) et vérifie la taille de chaque fichier.
fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    for e in WalkDir::new(src) {
        let e = e?;
        let rel = e.path().strip_prefix(src)?;
        let target = dest.join(rel);
        if e.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if e.file_type().is_file() {
            let n = fs::copy(e.path(), &target)?;
            // Windows refuse de vider sur disque un fichier ouvert en lecture seule.
            fs::OpenOptions::new().write(true).open(&target)?.sync_all()?;
            if n != e.metadata()?.len() || fs::metadata(&target)?.len() != n {
                bail!("copie incomplète de {}", rel.display());
            }
        }
    }
    Ok(())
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
    fn move_keeps_points_restorable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("d");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "un").unwrap();
        let store = Store::new(tmp.path(), "f");
        let s = store.create(&root, &state(&root), MANUAL).unwrap().unwrap();

        let dest = Store::at(tmp.path().join("ailleurs"), "f");
        store.move_to(&dest).unwrap();
        assert!(!store.dir().exists());
        assert_eq!(dest.list().len(), 1);

        // Copie (comme entre deux disques) puis retour.
        copy_tree(dest.dir(), store.dir()).unwrap();
        assert_eq!(store.list().len(), 1);
        fs::remove_dir_all(dest.dir()).unwrap();

        // Destination déjà occupée : refus, rien n'est perdu.
        fs::create_dir_all(dest.dir()).unwrap();
        fs::write(dest.dir().join("x"), "x").unwrap();
        assert!(store.move_to(&dest).is_err());
        assert_eq!(store.list().len(), 1);

        fs::remove_file(root.join("a.txt")).unwrap();
        store.restore(&store.load(&s.id).unwrap(), &root, &state(&root)).unwrap();
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"un");
    }

    #[test]
    fn prune_keeps_latest_and_needed_blocks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("d");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "un").unwrap();
        let store = Store::new(tmp.path(), "f");
        let s = store.create(&root, &state(&root), MANUAL).unwrap().unwrap();
        store.prune(0, None).unwrap();
        assert_eq!(store.list().len(), 1);
        let m = store.load(&s.id).unwrap();
        fs::remove_file(root.join("a.txt")).unwrap();
        store.restore(&m, &root, &state(&root)).unwrap();
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"un");
    }

    #[test]
    fn prune_thins_old_hourly_points() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("d");
        fs::create_dir_all(&root).unwrap();
        let store = Store::new(tmp.path(), "f");
        let point = |content: &str, kind: &str, time: i64| {
            fs::write(root.join("a.txt"), content).unwrap();
            let mut s = store.create(&root, &state(&root), kind).unwrap().unwrap();
            s.time = time;
            fs::write(store.manifests().join(format!("{}.json", s.id)), serde_json::to_vec(&s).unwrap()).unwrap();
            s.id
        };
        let now = chrono::Utc::now().timestamp();
        let day = |days: i64, hour: u32| {
            let d = chrono::Local::now().date_naive() - chrono::Days::new(days as u64);
            d.and_hms_opt(hour, 0, 0).unwrap().and_local_timezone(chrono::Local).unwrap().timestamp()
        };
        let very_old = point("0", AUTO, day(40, 12));
        let morning = point("1", AUTO, day(3, 9));
        let manual = point("2", MANUAL, day(3, 12));
        let evening = point("3", AUTO, day(3, 18));
        let recent_a = point("4", AUTO, now - 5 * 3600);
        let recent_b = point("5", AUTO, now - 3600);

        store.prune(30, None).unwrap();
        let kept: HashSet<String> = store.list().into_iter().map(|s| s.id).collect();
        // Récents : tous gardés ; il y a 3 jours : le dernier automatique + le manuel ; trop vieux : supprimé.
        for id in [&recent_a, &recent_b, &evening, &manual] {
            assert!(kept.contains(id), "{id} aurait dû être gardé");
        }
        assert!(!kept.contains(&morning) && !kept.contains(&very_old));
        // Le contenu d'un point gardé reste restaurable après le ménage des blocs.
        let m = store.load(&evening).unwrap();
        store.restore(&m, &root, &state(&root)).unwrap();
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"3");
    }

    #[test]
    fn prune_keeps_at_most_n_automatic_points() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("d");
        fs::create_dir_all(&root).unwrap();
        let store = Store::new(tmp.path(), "f");
        let now = chrono::Utc::now().timestamp();
        let point = |content: &str, kind: &str, time: i64| {
            fs::write(root.join("a.txt"), content).unwrap();
            let mut s = store.create(&root, &state(&root), kind).unwrap().unwrap();
            s.time = time;
            fs::write(store.manifests().join(format!("{}.json", s.id)), serde_json::to_vec(&s).unwrap()).unwrap();
            s.id
        };
        let a1 = point("1", AUTO, now - 5 * 3600);
        let manual = point("2", MANUAL, now - 4 * 3600);
        let a2 = point("3", AUTO, now - 3 * 3600);
        let before = point("4", BEFORE_RESTORE, now - 2 * 3600);
        let a3 = point("5", AUTO, now - 3600);

        store.prune(30, Some(2)).unwrap();
        let kept: HashSet<String> = store.list().into_iter().map(|s| s.id).collect();
        // Les 2 automatiques les plus récents, plus les points manuels et « avant restauration ».
        for id in [&a3, &a2, &manual, &before] {
            assert!(kept.contains(id), "{id} aurait dû être gardé");
        }
        assert!(!kept.contains(&a1));
        assert_eq!(kept.len(), 4);
    }
}
