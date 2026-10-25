//! Lancement automatique de SyncFiles à l'ouverture de session.
//! macOS : LaunchAgent · Windows : clé « Run » du registre · Linux : ~/.config/autostart.

#[cfg(unix)]
use std::path::PathBuf;

use anyhow::{anyhow, Result};

use crate::Options;

/// Arguments pour lancer l'instance d'arrière-plan avec les mêmes réglages.
pub fn run_args(opts: &Options) -> Vec<String> {
    let mut args = vec![
        "run".into(),
        "--no-browser".into(),
        "--home".into(),
        opts.home.to_string_lossy().into_owned(),
        "--ui-port".into(),
        opts.ui_port.to_string(),
        "--sync-port".into(),
        opts.sync_port.to_string(),
    ];
    if !opts.mdns {
        args.push("--no-discovery".into());
    }
    args
}

fn exe() -> Result<String> {
    Ok(std::env::current_exe()?.to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
fn entry_path() -> Result<PathBuf> {
    let home = directories::UserDirs::new().ok_or_else(|| anyhow!("dossier personnel introuvable"))?;
    Ok(home.home_dir().join("Library/LaunchAgents/fr.syncfiles.agent.plist"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn entry_path() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().ok_or_else(|| anyhow!("dossier personnel introuvable"))?;
    Ok(base.config_dir().join("autostart/syncfiles.desktop"))
}

#[cfg(unix)]
pub fn is_enabled() -> bool {
    entry_path().is_ok_and(|p| p.exists())
}

#[cfg(unix)]
pub fn set(enabled: bool, opts: &Options) -> Result<()> {
    let path = entry_path()?;
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut args = vec![exe()?];
    args.extend(run_args(opts));
    std::fs::write(&path, entry_contents(&args))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn entry_contents(args: &[String]) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let args: String = args.iter().map(|a| format!("\n        <string>{}</string>", esc(a))).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>fr.syncfiles.agent</string>
    <key>ProgramArguments</key>
    <array>{args}
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn entry_contents(args: &[String]) -> String {
    let exec: Vec<String> = args.iter().map(|a| format!("\"{}\"", a.replace('"', "\\\""))).collect();
    format!(
        "[Desktop Entry]\nType=Application\nName=SyncFiles\nComment=Synchronisation de dossiers\nExec={}\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n",
        exec.join(" ")
    )
}

#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("reg").args(args).creation_flags(CREATE_NO_WINDOW).output()
}

#[cfg(windows)]
pub fn is_enabled() -> bool {
    reg(&["query", RUN_KEY, "/v", "SyncFiles"]).is_ok_and(|o| o.status.success())
}

#[cfg(windows)]
pub fn set(enabled: bool, opts: &Options) -> Result<()> {
    let out = if enabled {
        let mut parts = vec![format!("\"{}\"", exe()?)];
        parts.extend(run_args(opts).iter().map(|a| format!("\"{a}\"")));
        reg(&["add", RUN_KEY, "/v", "SyncFiles", "/t", "REG_SZ", "/d", &parts.join(" "), "/f"])?
    } else {
        if !is_enabled() {
            return Ok(());
        }
        reg(&["delete", RUN_KEY, "/v", "SyncFiles", "/f"])?
    };
    if !out.status.success() {
        return Err(anyhow!("le registre a refusé la modification"));
    }
    Ok(())
}
