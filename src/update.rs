//! Les mises à jour viennent uniquement des releases stables de srihane/syncfiles.
//! L'interface confirme un numéro de version, jamais une URL ou un chemin.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use parking_lot::Mutex;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{autostart, App};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/srihane/syncfiles/releases/latest";
const DOWNLOAD: &str = "https://github.com/srihane/syncfiles/releases/download";
const MAX_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Updates {
    pub status: Mutex<Option<Status>>,
    operation: tokio::sync::Mutex<()>,
}

#[derive(Clone, Serialize)]
pub(crate) struct Status {
    pub latest: String,
    pub available: bool,
    pub installable: bool,
    #[serde(skip)]
    asset: Option<Asset>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Clone, Deserialize, PartialEq)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Package {
    MacApp,
    MacCli,
    Windows,
    Linux,
}

impl Package {
    fn current(exe: &Path) -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", _) if exe.ends_with("Contents/MacOS/syncfiles")
                && exe.ancestors().nth(3)?.extension()? == "app" => Some(Self::MacApp),
            ("macos", _) => Some(Self::MacCli),
            ("windows", "x86_64") => Some(Self::Windows),
            ("linux", "x86_64") => Some(Self::Linux),
            _ => None,
        }
    }

    fn filename(self, v: &str) -> String {
        match self {
            Self::MacApp => format!("SyncFiles-{v}-macos.zip"),
            Self::MacCli => format!("syncfiles-{v}-macos-cli.tar.gz"),
            Self::Windows => format!("SyncFiles-{v}-windows-x64.exe"),
            Self::Linux => format!("syncfiles-{v}-linux-x64.tar.gz"),
        }
    }
}

fn select(release: Release, current: &str, package: Option<Package>) -> Result<Status> {
    let latest = release.tag_name.strip_prefix('v').context("Tag GitHub inattendu")?;
    let version = Version::parse(latest)?;
    ensure!(!release.draft && !release.prerelease && version.pre.is_empty() && version.build.is_empty(), "Version non stable");
    let available = version > Version::parse(current)?;
    let asset = package.and_then(|p| {
        let name = p.filename(latest);
        release.assets.into_iter().find(|a| {
            a.name == name && (1..=MAX_SIZE).contains(&a.size)
                && a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"))
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    });
    Ok(Status { latest: latest.into(), available, installable: available && asset.is_some(), asset })
}

fn get(url: &str, seconds: u64, limit: u64) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .user_agent(concat!("SyncFiles/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build().into();
    let mut res = agent.get(url).call()?;
    ensure!(res.status().is_success(), "Réponse GitHub inattendue");
    Ok(res.body_mut().with_config().limit(limit).read_to_vec()?)
}

fn latest() -> Result<Status> {
    let data = get(API, 12, 1024 * 1024)?;
    select(serde_json::from_slice(&data)?, CURRENT, Package::current(&std::env::current_exe()?))
}

pub(crate) async fn check(app: &App) -> Result<Status> {
    let _guard = app.updates.operation.try_lock().context("Vérification ou installation déjà en cours")?;
    let status = tokio::task::spawn_blocking(latest).await?
        .context("Impossible de vérifier les mises à jour sur GitHub. Réessayez plus tard.")?;
    *app.updates.status.lock() = Some(status.clone());
    app.emit();
    Ok(status)
}

pub(crate) async fn periodic_check(app: Arc<App>) {
    if std::env::var_os("SYNCFILES_NO_UPDATE_CHECK").is_some() {
        return;
    }
    loop {
        if let Err(e) = check(&app).await {
            tracing::debug!("mise à jour : {e:#}");
        }
        tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
    }
}

fn verify(asset: &Asset, data: &[u8]) -> Result<()> {
    let digest = format!("sha256:{:x}", Sha256::digest(data));
    ensure!(data.len() as u64 == asset.size && asset.digest.as_ref() == Some(&digest),
        "Le téléchargement ne correspond pas à l’empreinte SHA-256 publiée par GitHub.");
    Ok(())
}

pub(crate) async fn install(app: Arc<App>, version: String) -> Result<()> {
    // L'opération doit aller au bout même si l'onglet est fermé pendant le téléchargement.
    tokio::task::spawn_blocking(move || {
        let _guard = app.updates.operation.try_lock().context("Vérification ou installation déjà en cours")?;
        let offered = app.updates.status.lock().clone()
            .filter(|s| s.latest == version && s.installable)
            .context("Vérifiez d’abord la version disponible.")?;
        let fresh = latest().context("Impossible de confirmer la version sur GitHub.")?;
        ensure!(fresh.latest == version && fresh.asset == offered.asset, "La release a changé. Relancez la vérification.");
        let asset = fresh.asset.context("Fichier indisponible")?;
        let url = format!("{DOWNLOAD}/v{version}/{}", asset.name);
        let data = get(&url, 180, MAX_SIZE).context("Échec du téléchargement depuis GitHub.")?;
        verify(&asset, &data)?;
        let exe = std::env::current_exe()?;
        let package = Package::current(&exe).context("Plateforme non prise en charge")?;
        let staged = stage(package, &exe, &data).context("Impossible de préparer la mise à jour. Vérifiez les droits d’écriture et l’espace disponible.")?;
        let guards = app.lock_for_update()?;
        staged.replace().context("Impossible de remplacer SyncFiles. Utilisez le téléchargement manuel.")?;
        let mut opts = app.opts.clone();
        opts.ui_port = app.ui_port();
        opts.sync_port = app.sync_port();
        let mut cmd = Command::new(&exe);
        cmd.args(autostart::run_args(&opts)).env("SYNCFILES_RESTART", "1")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.spawn().context("Mise à jour installée. Arrêtez puis relancez SyncFiles pour l’activer.")?;
        *app.updates.status.lock() = None;
        app.quit_after_operations(guards);
        Ok(())
    }).await?
}

struct Staged {
    _dir: tempfile::TempDir,
    source: PathBuf,
    target: PathBuf,
}

fn stage(package: Package, exe: &Path, data: &[u8]) -> Result<Staged> {
    let target = if package == Package::MacApp {
        exe.ancestors().nth(3).context("Application introuvable")?
    } else {
        exe
    };
    let dir = tempfile::Builder::new().prefix(".syncfiles-update-").tempdir_in(target.parent().context("Emplacement inconnu")?)?;
    let archive = dir.path().join("download");
    std::fs::write(&archive, data)?;
    let source = match package {
        Package::Windows => archive,
        Package::MacApp => {
            let status = Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(&archive).arg(dir.path()).status()?;
            let bundle = dir.path().join("SyncFiles.app");
            ensure!(status.success() && bundle.join("Contents/MacOS/syncfiles").is_file(), "Application incomplète");
            bundle
        }
        Package::MacCli | Package::Linux => {
            let status = Command::new("/usr/bin/tar").arg("-xzf").arg(&archive).arg("-C").arg(dir.path()).arg("syncfiles").status()?;
            ensure!(status.success(), "Extraction impossible");
            dir.path().join("syncfiles")
        }
    };
    ensure!(!source.is_symlink() && source.exists(), "Fichier de mise à jour introuvable");
    Ok(Staged { _dir: dir, source, target: target.into() })
}

impl Staged {
    fn replace(self) -> Result<()> {
        #[cfg(target_os = "macos")]
        if self.source.is_dir() {
            use std::ffi::CString;
            use std::os::unix::ffi::OsStrExt;
            let src = CString::new(self.source.as_os_str().as_bytes())?;
            let dst = CString::new(self.target.as_os_str().as_bytes())?;
            // Échange atomique des deux bundles complets, signature et Info.plist inclus.
            // SAFETY: les deux chaînes C restent valides pendant l'appel.
            if unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_SWAP) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            return Ok(());
        }
        #[cfg(unix)]
        std::fs::rename(self.source, self.target)?;
        #[cfg(windows)]
        {
            ensure!(self.target == std::env::current_exe()?, "Exécutable différent");
            self_replace::self_replace(&self.source)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: "SyncFiles-0.10.0-windows-x64.exe".into(),
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
            }],
        }
    }

    #[test]
    fn only_a_newer_stable_release_for_this_platform_is_installable() {
        let win = Some(Package::Windows);
        let status = select(release("v0.10.0"), "0.9.9", win).unwrap();
        assert!(status.available && status.installable);
        assert!(!select(release("v0.10.0"), "0.10.0", win).unwrap().available);
        assert!(!select(release("v0.10.0"), "1.0.0", win).unwrap().installable);
        assert!(!select(release("v0.10.0"), "0.9.9", Some(Package::MacApp)).unwrap().installable);
        for bad in ["v0.11.0-beta.1", "v../latest", "latest"] {
            assert!(select(release(bad), "0.9.9", win).is_err());
        }
        let mut draft = release("v0.10.0");
        draft.draft = true;
        assert!(select(draft, "0.9.9", win).is_err());
    }

    #[test]
    fn refuses_missing_or_incorrect_digests_and_sizes() {
        let mut r = release("v0.10.0");
        verify(&r.assets[0], b"abc").unwrap();
        assert!(verify(&r.assets[0], b"abd").is_err());
        r.assets[0].size = 2;
        assert!(verify(&r.assets[0], b"abc").is_err());
        r.assets[0].digest = None;
        assert!(!select(r, "0.9.9", Some(Package::Windows)).unwrap().installable);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn replaces_whole_mac_bundle_including_metadata() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("Ancien nom.app");
        let new = root.path().join("SyncFiles.app");
        let bin = "Contents/MacOS/syncfiles";
        for (dir, version) in [(&old, "old"), (&new, "new")] {
            std::fs::create_dir_all(dir.join("Contents/MacOS")).unwrap();
            std::fs::write(dir.join(bin), version).unwrap();
            std::fs::write(dir.join("Contents/Info.plist"), version).unwrap();
        }
        let archive = root.path().join("release.zip");
        assert!(Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"])
            .arg(&new).arg(&archive).status().unwrap().success());
        let exe = old.join(bin);
        let kind = Package::current(&exe).unwrap();
        assert!(kind == Package::MacApp);
        stage(kind, &exe, &std::fs::read(archive).unwrap()).unwrap().replace().unwrap();
        assert_eq!(std::fs::read(exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old.join("Contents/Info.plist")).unwrap(), b"new");
    }
}
