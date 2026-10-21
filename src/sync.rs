//! Décision pure : que faire d'une entrée distante par rapport à l'entrée locale ?

use std::path::{Path, PathBuf};

use crate::config::{ConflictPolicy, FolderMode};
use crate::index::{Cmp, FileInfo, Vector};

#[derive(Debug)]
pub enum Action {
    Nothing,
    /// Même contenu : on n'enregistre que la nouvelle entrée (version fusionnée).
    Adopt(FileInfo),
    /// Récupérer la version distante (ou appliquer sa suppression).
    Fetch { remote: FileInfo, version: Vector, conflict_copy: bool },
    /// Politique « Me demander » : on laisse l'utilisateur trancher.
    Conflict,
}

/// Vrai si la version locale l'emporte selon « la plus récente gagne ».
/// La règle est antisymétrique pour que les deux machines désignent le même gagnant.
pub fn local_is_newest(l: &FileInfo, r: &FileInfo) -> bool {
    if l.deleted != r.deleted {
        return !l.deleted; // une modification l'emporte sur une suppression
    }
    if l.mtime != r.mtime {
        return l.mtime > r.mtime;
    }
    if l.modified_by != r.modified_by {
        return l.modified_by > r.modified_by;
    }
    l.hash > r.hash
}

pub fn decide(local: Option<&FileInfo>, r: &FileInfo, policy: ConflictPolicy, mode: FolderMode) -> Action {
    if mode == FolderMode::SendOnly {
        return Action::Nothing;
    }
    let Some(l) = local else {
        return if r.deleted {
            Action::Adopt(r.clone())
        } else {
            Action::Fetch { remote: r.clone(), version: r.version.clone(), conflict_copy: false }
        };
    };
    match l.version.compare(&r.version) {
        Cmp::Equal | Cmp::Greater => Action::Nothing,
        Cmp::Less => {
            if l.same_content(r) {
                let mut e = l.clone();
                e.version = r.version.clone();
                Action::Adopt(e)
            } else {
                Action::Fetch { remote: r.clone(), version: r.version.clone(), conflict_copy: false }
            }
        }
        Cmp::Concurrent => {
            let merged = l.version.merge(&r.version);
            if l.same_content(r) {
                let mut e = l.clone();
                e.version = merged;
                return Action::Adopt(e);
            }
            let policy = if mode == FolderMode::ReceiveOnly { ConflictPolicy::PreferRemote } else { policy };
            let local_wins = match policy {
                ConflictPolicy::PreferLocal => true,
                ConflictPolicy::PreferRemote => false,
                ConflictPolicy::Ask => return Action::Conflict,
                ConflictPolicy::KeepBoth | ConflictPolicy::Newest => local_is_newest(l, r),
            };
            // Le gagnant ne fait rien : c'est le perdant qui adopte la version gagnante
            // avec un vecteur fusionné, que le gagnant adoptera ensuite sans transfert.
            if local_wins {
                Action::Nothing
            } else {
                Action::Fetch {
                    remote: r.clone(),
                    version: merged,
                    conflict_copy: policy == ConflictPolicy::KeepBoth && !l.deleted,
                }
            }
        }
    }
}

/// `photo.jpg` → `photo.sync-conflict-20261021-101500-ABCD.jpg`
pub fn conflict_name(path: &Path, device: &str) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let date = chrono::Local::now().format("%Y%m%d-%H%M%S");
    path.with_file_name(format!("{stem}.sync-conflict-{date}-{device}{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(content: &str, mtime: i64, version: Vector, by: u64) -> FileInfo {
        FileInfo {
            path: "f.txt".into(),
            size: content.len() as u64,
            mtime,
            deleted: false,
            hash: *blake3::hash(content.as_bytes()).as_bytes(),
            blocks: vec![],
            version,
            modified_by: by,
        }
    }

    fn concurrent_pair() -> (FileInfo, FileInfo) {
        let base = Vector::default().bump(1);
        (file("local", 100, base.bump(1), 1), file("remote", 200, base.bump(2), 2))
    }

    #[test]
    fn newer_remote_is_fetched() {
        let base = Vector::default().bump(1);
        let l = file("a", 1, base.clone(), 1);
        let r = file("b", 2, base.bump(2), 2);
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::KeepBoth, FolderMode::SendReceive), Action::Fetch { conflict_copy: false, .. }));
        assert!(matches!(decide(Some(&r), &l, ConflictPolicy::KeepBoth, FolderMode::SendReceive), Action::Nothing));
    }

    #[test]
    fn each_policy_picks_one_winner_on_both_sides() {
        let (l, r) = concurrent_pair();
        for policy in [ConflictPolicy::KeepBoth, ConflictPolicy::Newest, ConflictPolicy::PreferLocal] {
            let here = decide(Some(&l), &r, policy, FolderMode::SendReceive);
            let there = decide(Some(&r), &l, policy.mirrored(), FolderMode::SendReceive);
            let fetches = [&here, &there].iter().filter(|a| matches!(a, Action::Fetch { .. })).count();
            assert_eq!(fetches, 1, "{policy:?}");
        }
        // Newest/KeepBoth : la version distante est plus récente, c'est donc ici qu'on récupère.
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::KeepBoth, FolderMode::SendReceive), Action::Fetch { conflict_copy: true, .. }));
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::Newest, FolderMode::SendReceive), Action::Fetch { conflict_copy: false, .. }));
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::PreferLocal, FolderMode::SendReceive), Action::Nothing));
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::Ask, FolderMode::SendReceive), Action::Conflict));
    }

    #[test]
    fn identical_content_merges_silently() {
        let (l, mut r) = concurrent_pair();
        r.hash = l.hash;
        r.size = l.size;
        match decide(Some(&l), &r, ConflictPolicy::Ask, FolderMode::SendReceive) {
            Action::Adopt(e) => assert_eq!(e.version, l.version.merge(&r.version)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn modification_beats_deletion() {
        let (mut l, r) = concurrent_pair();
        l.deleted = true;
        l.mtime = 999;
        assert!(matches!(decide(Some(&l), &r, ConflictPolicy::Newest, FolderMode::SendReceive), Action::Fetch { .. }));
    }
}
