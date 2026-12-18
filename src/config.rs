//! Configuration persistante : machines associées, dossiers et liens.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// La version perdante est conservée sous un nom « sync-conflict ».
    KeepBoth,
    /// La version modifiée en dernier gagne.
    Newest,
    /// Cette machine gagne toujours.
    PreferLocal,
    /// L'autre machine gagne toujours.
    PreferRemote,
    /// L'utilisateur tranche dans l'interface.
    Ask,
}

impl ConflictPolicy {
    /// La même règle vue depuis l'autre machine.
    pub fn mirrored(self) -> Self {
        match self {
            Self::PreferLocal => Self::PreferRemote,
            Self::PreferRemote => Self::PreferLocal,
            other => other,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FolderMode {
    SendReceive,
    SendOnly,
    ReceiveOnly,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DeviceConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub addresses: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FolderLink {
    pub device_id: String,
    pub policy: ConflictPolicy,
    /// Dernière modification de la règle de ce partage, en millisecondes.
    #[serde(default)]
    pub policy_revision: u64,
    /// `false` tant que l'autre machine n'a pas accepté l'invitation.
    pub accepted: bool,
}

impl FolderLink {
    pub fn change_policy(&mut self, policy: ConflictPolicy) {
        self.policy = policy;
        // Une modification vue puis remplacée reste ordonnée même si les horloges diffèrent.
        self.policy_revision = (chrono::Utc::now().timestamp_millis() as u64).max(self.policy_revision.saturating_add(1));
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FolderConfig {
    pub id: String,
    pub label: String,
    pub path: PathBuf,
    pub mode: FolderMode,
    #[serde(default)]
    pub paused: bool,
    /// Durée de conservation des points de restauration, en jours.
    #[serde(default = "default_snapshot_days")]
    pub snapshot_days: u32,
    /// Où ranger les points de restauration (un sous-dossier par dossier synchronisé).
    /// `None` : dans le dossier de configuration de SyncFiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_dir: Option<PathBuf>,
    #[serde(default)]
    pub links: Vec<FolderLink>,
}

fn default_snapshot_days() -> u32 {
    30
}

impl FolderConfig {
    pub fn link(&self, device_id: &str) -> Option<&FolderLink> {
        self.links.iter().find(|l| l.device_id == device_id)
    }
}

/// Versions (points de restauration) automatiques, réglées pour tous les dossiers de cette machine.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionsConfig {
    /// Désactivé par défaut : seuls les points créés à la main (et avant une restauration) existent.
    #[serde(default)]
    pub enabled: bool,
    /// Intervalle entre deux points automatiques d'un même dossier, en minutes.
    #[serde(default = "default_every_minutes")]
    pub every_minutes: u32,
    /// Nombre maximum de points automatiques gardés par dossier (les plus récents).
    #[serde(default = "default_max_versions")]
    pub max_versions: u32,
}

fn default_every_minutes() -> u32 {
    60
}

fn default_max_versions() -> u32 {
    2
}

impl Default for VersionsConfig {
    fn default() -> Self {
        Self { enabled: false, every_minutes: default_every_minutes(), max_versions: default_max_versions() }
    }
}

/// Bornes de l'intervalle, en minutes (de 5 minutes à 1 semaine), et du nombre de versions gardées.
pub const VERSION_INTERVAL_MIN: u32 = 5;
pub const VERSION_INTERVAL_MAX: u32 = 7 * 24 * 60;
pub const MAX_VERSIONS_LIMIT: u32 = 1000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Config {
    pub name: String,
    #[serde(default)]
    pub devices: Vec<DeviceConfig>,
    #[serde(default)]
    pub folders: Vec<FolderConfig>,
    #[serde(default)]
    pub versions: VersionsConfig,
}

impl Config {
    pub fn load(home: &Path) -> Result<Self> {
        let path = home.join("config.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        let path = home.join("config.json");
        let tmp = home.join("config.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn device(&self, id: &str) -> Option<&DeviceConfig> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn folder(&self, id: &str) -> Option<&FolderConfig> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn folder_mut(&mut self, id: &str) -> Option<&mut FolderConfig> {
        self.folders.iter_mut().find(|f| f.id == id)
    }
}
