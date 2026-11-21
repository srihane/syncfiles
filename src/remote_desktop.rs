//! Bureau à distance : ouvre l'outil de contrôle d'écran installé (RDP, partage d'écran, RustDesk)
//! vers l'adresse d'une machine associée. SyncFiles ne transporte pas l'écran lui-même.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// Bureau à distance Windows (Remote Desktop Protocol).
    Rdp,
    /// Partage d'écran macOS, ou tout client VNC.
    Vnc,
    /// RustDesk, installé sur les deux machines.
    Rustdesk,
    /// Terminal SSH (serveurs).
    Ssh,
}

/// Adresse utilisable dans une URL ou un fichier .rdp (IPv6 entre crochets, IPv4 « mappée » simplifiée).
pub fn host(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

/// Commande SSH à taper pour se connecter.
pub fn ssh_command(ip: IpAddr, user: Option<&str>) -> String {
    let target = match ip.to_canonical() {
        IpAddr::V6(v6) => v6.to_string(), // ssh n'accepte pas les crochets
        IpAddr::V4(v4) => v4.to_string(),
    };
    match user.map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => format!("ssh {u}@{target}"),
        None => format!("ssh {target}"),
    }
}

/// Lance l'outil choisi. `rustdesk_id` : identifiant RustDesk de l'autre machine (sinon son adresse IP).
/// `dir` : où écrire le fichier .rdp. Renvoie une phrase décrivant ce qui a été ouvert.
pub fn launch(method: Method, ip: IpAddr, name: &str, rustdesk_id: Option<&str>, dir: &Path) -> Result<String> {
    let h = host(ip);
    match method {
        Method::Rdp => {
            let file = write_rdp(dir, name, &h)?;
            open::that(&file).map_err(|_| {
                anyhow!(if cfg!(target_os = "macos") {
                    "Aucune application ne sait ouvrir le Bureau à distance : installez « Windows App » (Mac App Store)"
                } else {
                    "Aucune application ne sait ouvrir le Bureau à distance (fichier .rdp)"
                })
            })?;
            Ok(format!("Bureau à distance ouvert vers {h}"))
        }
        Method::Vnc => {
            open::that(format!("vnc://{h}")).map_err(|_| {
                anyhow!(if cfg!(target_os = "macos") {
                    "Impossible d'ouvrir le Partage d'écran"
                } else {
                    "Aucun client VNC installé (par ex. TigerVNC ou RealVNC Viewer)"
                })
            })?;
            Ok(format!("Partage d'écran ouvert vers {h}"))
        }
        Method::Rustdesk => {
            let exe = rustdesk_exe().ok_or_else(|| anyhow!("RustDesk n'est pas installé sur cette machine (https://rustdesk.com)"))?;
            let target = rustdesk_id.map(|s| s.trim().replace(' ', "")).filter(|s| !s.is_empty()).unwrap_or_else(|| h.trim_matches(['[', ']']).to_string());
            std::process::Command::new(&exe).arg("--connect").arg(&target).spawn().with_context(|| format!("Impossible de lancer {}", exe.display()))?;
            Ok(format!("RustDesk ouvert vers {target}"))
        }
        Method::Ssh => bail!("SSH s'ouvre dans un terminal : {}", ssh_command(ip, None)),
    }
}

/// Fichier .rdp minimal : adresse, identifiants demandés à la connexion.
fn write_rdp(dir: &Path, name: &str, host: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let file = dir.join(format!("{}.rdp", if safe.is_empty() { "machine" } else { &safe }));
    std::fs::write(&file, format!("full address:s:{host}\r\nprompt for credentials:i:1\r\nscreen mode id:i:2\r\n"))?;
    Ok(file)
}

fn rustdesk_exe() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        candidates.push("/Applications/RustDesk.app/Contents/MacOS/rustdesk".into());
        if let Some(home) = directories::UserDirs::new() {
            candidates.push(home.home_dir().join("Applications/RustDesk.app/Contents/MacOS/rustdesk"));
        }
    } else if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                candidates.push(PathBuf::from(&base).join("RustDesk").join("rustdesk.exe"));
                candidates.push(PathBuf::from(base).join("Programs").join("RustDesk").join("rustdesk.exe"));
            }
        }
    }
    let exe_name = if cfg!(windows) { "rustdesk.exe" } else { "rustdesk" };
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|d| d.join(exe_name)));
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_ssh() {
        let v4: IpAddr = "192.168.1.20".parse().unwrap();
        let mapped: IpAddr = "::ffff:192.168.1.20".parse().unwrap();
        let v6: IpAddr = "fe80::1".parse().unwrap();
        assert_eq!(host(v4), "192.168.1.20");
        assert_eq!(host(mapped), "192.168.1.20");
        assert_eq!(host(v6), "[fe80::1]");
        assert_eq!(ssh_command(v4, Some("admin")), "ssh admin@192.168.1.20");
        assert_eq!(ssh_command(v6, None), "ssh fe80::1");
    }

    #[test]
    fn rdp_file() {
        let dir = tempfile::tempdir().unwrap();
        let f = write_rdp(dir.path(), "DESKTOP-DKDGA77", "192.168.1.20").unwrap();
        assert!(f.ends_with("DESKTOP-DKDGA77.rdp"));
        assert!(std::fs::read_to_string(f).unwrap().starts_with("full address:s:192.168.1.20\r\n"));
    }
}
