// En release sous Windows : pas de fenêtre de console, SyncFiles tourne en arrière-plan.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::{IsTerminal, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::Value;
use syncfiles::{autostart, App, Options, DEFAULT_SYNC_PORT, DEFAULT_UI_PORT};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "syncfiles", version, about = "Synchronise des dossiers entre vos machines, depuis une interface web locale.")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Dossier de configuration (par défaut : dossier de config de l'utilisateur)
    #[arg(long, global = true)]
    home: Option<PathBuf>,
    /// Port de l'interface web (accessible uniquement depuis cette machine)
    #[arg(long, global = true, default_value_t = DEFAULT_UI_PORT)]
    ui_port: u16,
    /// Port de synchronisation entre machines
    #[arg(long, global = true, default_value_t = DEFAULT_SYNC_PORT)]
    sync_port: u16,
    /// Ne pas ouvrir le navigateur
    #[arg(long, global = true)]
    no_browser: bool,
    /// Désactiver la découverte automatique sur le réseau local
    #[arg(long, global = true)]
    no_discovery: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lance SyncFiles en arrière-plan et ouvre l'interface (commande par défaut)
    Start,
    /// Arrête SyncFiles
    Stop,
    /// Affiche l'état : dossiers, machines, lancement au démarrage
    Status,
    /// Ouvre l'interface dans le navigateur
    Open,
    /// Active ou désactive le lancement à l'ouverture de session
    Autostart {
        #[arg(value_enum)]
        action: Option<OnOff>,
    },
    /// Lance SyncFiles au premier plan (journaux dans le terminal, Ctrl+C pour arrêter)
    Run,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnOff {
    On,
    Off,
}

impl Cli {
    fn options(&self) -> Options {
        Options {
            home: self.home.clone().unwrap_or_else(|| {
                directories::ProjectDirs::from("", "", "SyncFiles")
                    .map(|d| d.config_dir().to_path_buf())
                    .unwrap_or_else(|| PathBuf::from(".syncfiles"))
            }),
            ui_port: self.ui_port,
            sync_port: self.sync_port,
            open_browser: !self.no_browser,
            mdns: !self.no_discovery,
            ui: true,
        }
    }

    fn url(&self) -> String {
        format!("http://localhost:{}", self.ui_port)
    }
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        None | Some(Cmd::Start) => start(&cli),
        Some(Cmd::Stop) => stop(&cli),
        Some(Cmd::Status) => status(&cli),
        Some(Cmd::Open) => open(&cli),
        Some(Cmd::Autostart { action }) => set_autostart(&cli, action),
        Some(Cmd::Run) => run(&cli),
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

// --- Dialogue avec l'instance en cours ------------------------------------------

/// Requête HTTP minimale vers l'interface locale ; renvoie le corps de la réponse.
fn http(ui_port: u16, method: &str, path: &str) -> Option<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], ui_port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let req = format!(
        "{method} {path} HTTP/1.0\r\nHost: localhost:{ui_port}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut resp = String::new();
    s.read_to_string(&mut resp).ok()?;
    resp.split_once("\r\n\r\n").map(|(_, body)| body.to_string())
}

/// L'état de l'instance en cours, ou `None` si SyncFiles n'est pas lancé.
fn running_state(ui_port: u16) -> Option<Value> {
    http(ui_port, "GET", "/api/state").and_then(|b| serde_json::from_str::<Value>(&b).ok()).filter(|v| v.get("me").is_some())
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

// --- Commandes -------------------------------------------------------------------------

fn start(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_some() {
        println!("SyncFiles est déjà lancé → {}", cli.url());
        return open(cli);
    }
    let opts = cli.options();
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(autostart::run_args(&opts)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut cmd);
    cmd.spawn()?;

    if !wait_until(Duration::from_secs(15), || running_state(cli.ui_port).is_some()) {
        bail!("SyncFiles n'a pas démarré. Détails dans {}", opts.home.join("syncfiles.log").display());
    }
    println!("SyncFiles tourne en arrière-plan → {}", cli.url());
    println!("Vous pouvez fermer ce terminal. Pour l'arrêter : syncfiles stop");
    open(cli)
}

/// Détache le processus du terminal : le fermer n'arrête pas SyncFiles.
fn detach(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid est async-signal-safe et n'utilise aucune mémoire partagée.
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }
}

fn stop(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_none() {
        println!("SyncFiles n'est pas lancé.");
        return Ok(());
    }
    http(cli.ui_port, "POST", "/api/quit");
    if !wait_until(Duration::from_secs(10), || running_state(cli.ui_port).is_none()) {
        bail!("SyncFiles ne s'est pas arrêté");
    }
    println!("SyncFiles est arrêté.");
    Ok(())
}

fn open(cli: &Cli) -> Result<()> {
    if running_state(cli.ui_port).is_none() {
        bail!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start");
    }
    if !cli.no_browser {
        let _ = open::that_detached(cli.url());
    }
    Ok(())
}

fn set_autostart(cli: &Cli, action: Option<OnOff>) -> Result<()> {
    match action {
        Some(OnOff::On) => {
            autostart::set(true, &cli.options())?;
            println!("SyncFiles se lancera à chaque ouverture de session.");
        }
        Some(OnOff::Off) => {
            autostart::set(false, &cli.options())?;
            println!("SyncFiles ne se lancera plus à l'ouverture de session.");
        }
        None => println!("Lancement au démarrage : {}", if autostart::is_enabled() { "activé" } else { "désactivé" }),
    }
    Ok(())
}

fn human_bytes(n: u64) -> String {
    let units = ["o", "Ko", "Mo", "Go", "To"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} o") } else { format!("{v:.1} {}", units[i]) }
}

fn status(cli: &Cli) -> Result<()> {
    let autostart = if autostart::is_enabled() { "activé" } else { "désactivé" };
    let Some(s) = running_state(cli.ui_port) else {
        println!("○ SyncFiles est arrêté   (lancement au démarrage : {autostart})");
        println!("  Lancer : syncfiles start");
        return Ok(());
    };
    let str_of = |v: &Value| v.as_str().unwrap_or("").to_string();
    println!("● SyncFiles est en marche → {}", cli.url());
    println!("  Machine   : {} ({})", str_of(&s["me"]["name"]), str_of(&s["me"]["id"]));
    if let Some(addr) = s["me"]["address"].as_str() {
        println!("  Adresse   : {addr}");
    }
    println!("  Démarrage : {autostart}");

    let folders = s["folders"].as_array().cloned().unwrap_or_default();
    println!("\nDossiers ({})", folders.len());
    if folders.is_empty() {
        println!("  aucun — ajoutez-en depuis l'interface : syncfiles open");
    }
    for f in &folders {
        let st = &f["status"];
        let state = if f["paused"].as_bool() == Some(true) {
            "En pause".to_string()
        } else {
            match st["state"].as_str() {
                Some("syncing") => format!("Synchronisation ({} fichiers restants)", st["need_files"]),
                Some("scanning") => "Analyse…".into(),
                Some("error") => format!("Erreur : {}", str_of(&st["error"])),
                _ => "À jour".into(),
            }
        };
        let links: Vec<String> = f["links"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| format!("{}{}", str_of(&l["name"]), if l["online"].as_bool() == Some(true) { "" } else { " (hors ligne)" }))
            .collect();
        println!("  {}  —  {}", str_of(&f["label"]), str_of(&f["path"]));
        println!(
            "      {state} · {} fichiers · {}{}",
            st["files"].as_u64().unwrap_or(0),
            human_bytes(st["bytes"].as_u64().unwrap_or(0)),
            if links.is_empty() { String::new() } else { format!(" · avec {}", links.join(", ")) }
        );
    }

    let devices = s["devices"].as_array().cloned().unwrap_or_default();
    println!("\nMachines ({})", devices.len());
    for d in &devices {
        let online = d["online"].as_bool() == Some(true);
        println!("  {} {}{}", if online { "●" } else { "○" }, str_of(&d["name"]), if online { "" } else { " (hors ligne)" });
    }
    let conflicts = s["conflicts"].as_array().map_or(0, |c| c.len());
    if conflicts > 0 {
        println!("\n⚠ {conflicts} conflit(s) à résoudre dans l'interface : syncfiles open");
    }
    Ok(())
}

/// Dans un terminal, les journaux s'affichent ; en arrière-plan, ils vont dans `syncfiles.log`.
fn init_logging(home: &Path) {
    let filter = || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("syncfiles=info"));
    if std::io::stdout().is_terminal() {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
        return;
    }
    let _ = std::fs::create_dir_all(home);
    let path = home.join("syncfiles.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 5 * 1024 * 1024) {
        let _ = std::fs::rename(&path, home.join("syncfiles.old.log"));
    }
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => tracing_subscriber::fmt()
            .with_env_filter(filter())
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .init(),
        Err(_) => tracing_subscriber::fmt().with_env_filter(filter()).init(),
    }
}

fn run(cli: &Cli) -> Result<()> {
    let opts = cli.options();
    init_logging(&opts.home);
    if running_state(cli.ui_port).is_some() {
        println!("SyncFiles est déjà lancé → {}", cli.url());
        return Ok(());
    }
    tokio::runtime::Runtime::new()?.block_on(async {
        let app = App::start(opts).await.inspect_err(|e| tracing::error!("démarrage impossible : {e:#}"))?;
        let url = format!("http://localhost:{}", app.ui_port());
        println!("\n  SyncFiles est lancé → {url}\n  Ctrl+C pour arrêter.\n");
        if app.opts.open_browser {
            let _ = open::that_detached(&url);
        }
        tokio::signal::ctrl_c().await?;
        Ok(())
    })
}
