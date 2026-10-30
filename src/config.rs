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
    /// `false` tant que l'autre machine n'a pas accepté l'invitation.
    pub accepted: bool,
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

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Config {
    pub name: String,
    #[serde(default)]
    pub devices: Vec<DeviceConfig>,
    #[serde(default)]
    pub folders: Vec<FolderConfig>,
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
