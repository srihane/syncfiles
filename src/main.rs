// En release sous Windows : pas de fenêtre de console, SyncFiles tourne en arrière-plan.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::{IsTerminal, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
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
    /// Vérifie la dernière version stable sur GitHub
    Update {
        /// Installe la version proposée et redémarre le service
        #[arg(long)]
        install: bool,
    },
    /// Active ou désactive le lancement à l'ouverture de session
    Autostart {
        #[arg(value_enum)]
        action: Option<OnOff>,
    },
    /// Met en pause la synchronisation d'un dossier
    Pause {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Reprend la synchronisation d'un dossier
    Resume {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Versions automatiques de tous les dossiers : on, off, fréquence (désactivées par défaut)
    AutoVersions {
        #[arg(value_enum)]
        action: Option<OnOff>,
        /// Fréquence : 5m, 30m, 1h, 6h… (de 5 minutes à 168 heures)
        #[arg(long, value_name = "DURÉE")]
        every: Option<String>,
        /// Nombre maximum de versions automatiques gardées par dossier (défaut : 2)
        #[arg(long, value_name = "N")]
        max: Option<u32>,
    },
    /// Liste les points de restauration d'un dossier
    Versions {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Crée maintenant un point de restauration
    Snapshot {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
    },
    /// Rembobine un dossier vers un point de restauration (met sa synchro en pause)
    Rollback {
        /// Nom, identifiant ou chemin du dossier
        dossier: String,
        /// Numéro affiché par « syncfiles versions » (1 = le plus récent) ou identifiant
        version: String,
        /// Ne pas demander de confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Lance SyncFiles au premier plan (journaux dans le terminal, Ctrl+C pour arrêter)
    Run,
    /// Machines : lister, associer, accepter une association, retirer
    #[command(subcommand)]
    Device(DeviceCmd),
    /// Dossiers : lister, ajouter, partager, arrêter
    #[command(subcommand)]
    Folder(FolderCmd),
    /// Invitations reçues : lister, accepter à un emplacement, refuser
    #[command(subcommand)]
    Invite(InviteCmd),
    /// Prise de main : piloter une autre machine (emplacements, pause, reprise)
    #[command(subcommand)]
    Control(ControlCmd),
}

#[derive(Subcommand)]
enum DeviceCmd {
    /// Machines associées, machines à proximité et demandes en attente
    List,
    /// Demande l'association à une machine (nom, identifiant ou adresse IP[:port]) et attend l'acceptation
    Pair {
        machine: String,
        /// Ne pas attendre que l'autre machine accepte
        #[arg(long)]
        no_wait: bool,
    },
    /// Accepte la demande d'association d'une machine (après vérification du code)
    Accept {
        machine: String,
        /// Code affiché sur l'autre machine : l'acceptation échoue s'il ne correspond pas
        #[arg(long)]
        code: Option<String>,
        /// Accepter sans demander de confirmation
        #[arg(long, short)]
        yes: bool,
    },
    /// Refuse la demande d'association d'une machine
    Refuse { machine: String },
    /// Retire une machine associée (aucun fichier n'est supprimé)
    Remove { machine: String },
    /// Ouvre le bureau à distance vers une machine (RustDesk, Bureau à distance Windows, Partage d'écran) ou s'y connecte en SSH
    Desktop {
        machine: String,
        /// Outil à utiliser
        #[arg(long = "with", value_enum, default_value_t = Desktop::Rustdesk)]
        with: Desktop,
        /// Identifiant RustDesk de l'autre machine (sinon : son adresse IP, avec l'accès direct par IP activé là-bas)
        #[arg(long)]
        id: Option<String>,
        /// Utilisateur pour SSH
        #[arg(long)]
        user: Option<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Desktop {
    /// RustDesk (installé sur les deux machines)
    Rustdesk,
    /// Bureau à distance Windows (fichier .rdp)
    Rdp,
    /// Partage d'écran macOS / client VNC
    Vnc,
    /// Terminal SSH, lancé directement
    Ssh,
}

impl Desktop {
    fn api(self) -> &'static str {
        match self {
            Desktop::Rustdesk => "rustdesk",
            Desktop::Rdp => "rdp",
            Desktop::Vnc => "vnc",
            Desktop::Ssh => "ssh",
        }
    }
}

#[derive(Subcommand)]
enum FolderCmd {
    /// Dossiers synchronisés et machines avec lesquelles ils sont partagés
    List,
    /// Ajoute un dossier à synchroniser (créé s'il n'existe pas)
    Add {
        /// Chemin du dossier sur cette machine
        chemin: String,
        /// Nom affiché (par défaut : nom du dossier)
        #[arg(long)]
        name: Option<String>,
        /// Machine avec laquelle le partager (répétable)
        #[arg(long = "share", value_name = "MACHINE")]
        share: Vec<String>,
        /// Règle en cas de conflit pour ces partages
        #[arg(long, value_enum, default_value_t = Policy::KeepBoth)]
        policy: Policy,
        /// Emplacement des points de restauration (par défaut : avec la configuration)
        #[arg(long, value_name = "DOSSIER")]
        versions_dir: Option<String>,
    },
    /// Partage un dossier avec une machine, ou change la règle de conflit d'un partage existant
    Share {
        dossier: String,
        machine: String,
        #[arg(long, value_enum, default_value_t = Policy::KeepBoth)]
        policy: Policy,
        /// Avec la main sur cette machine : y accepte aussitôt le partage à ce chemin (chemin de l'autre machine)
        #[arg(long, value_name = "CHEMIN")]
        place: Option<String>,
    },
    /// Arrête le partage d'un dossier avec une machine
    Unshare { dossier: String, machine: String },
    /// Arrête la synchro d'un dossier (les fichiers restent sur le disque)
    Remove { dossier: String },
}

#[derive(Subcommand)]
enum InviteCmd {
    /// Invitations reçues en attente
    List,
    /// Accepte une invitation et choisit où enregistrer le dossier sur cette machine
    Accept {
        /// Nom (ou identifiant) du dossier partagé
        dossier: String,
        /// Où l'enregistrer (par défaut : ~/<nom du dossier>)
        #[arg(long)]
        path: Option<String>,
        /// Machine qui partage (utile si deux machines partagent un dossier du même nom)
        #[arg(long, value_name = "MACHINE")]
        from: Option<String>,
        /// Règle en cas de conflit (par défaut : celle proposée)
        #[arg(long, value_enum)]
        policy: Option<Policy>,
    },
    /// Refuse une invitation
    Refuse {
        dossier: String,
        #[arg(long, value_name = "MACHINE")]
        from: Option<String>,
    },
}

#[derive(Subcommand)]
enum ControlCmd {
    /// Sur la machine à piloter : crée un code d'accès à usage unique (10 minutes)
    Code,
    /// Demande à prendre la main sur une machine (avec un code : accordé sans confirmation)
    Request {
        machine: String,
        /// Code créé sur l'autre machine avec « syncfiles control code »
        #[arg(long)]
        code: Option<String>,
        /// Ne pas attendre la réponse
        #[arg(long)]
        no_wait: bool,
    },
    /// Sur la machine pilotée : accepte la demande de prise de main d'une machine
    Accept { machine: String },
    /// Sur la machine pilotée : refuse la demande de prise de main d'une machine
    Refuse { machine: String },
    /// Met fin à la prise de main (des deux côtés), ou annule une demande en attente
    End { machine: String },
    /// Prises de main en cours et demandes en attente
    Status,
    /// Liste les dossiers d'une machine dont vous avez la main (par défaut : son dossier personnel)
    Browse {
        machine: String,
        /// Chemin sur l'autre machine (« ~ » = son dossier personnel : mettez-le entre guillemets)
        chemin: Option<String>,
    },
    /// Choisit où l'autre machine enregistre un dossier que vous lui partagez (accepte l'invitation là-bas)
    Place {
        machine: String,
        /// Votre dossier partagé avec elle (nom, identifiant ou chemin)
        dossier: String,
        /// Chemin sur l'autre machine
        chemin: String,
    },
    /// Met en pause, sur l'autre machine, un dossier partagé avec vous
    Pause { machine: String, dossier: String },
    /// Relance, sur l'autre machine, un dossier partagé avec vous
    Resume { machine: String, dossier: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum Policy {
    /// Garder les deux versions (la perdante est renommée « sync-conflict »)
    KeepBoth,
    /// La plus récente gagne
    Newest,
    /// Cette machine (celle où vous tapez la commande) gagne
    PreferLocal,
    /// L'autre machine (celle avec qui le dossier est partagé) gagne
    PreferRemote,
    /// Me demander (dans l'interface)
    Ask,
}

impl Policy {
    fn api(self) -> &'static str {
        match self {
            Policy::KeepBoth => "keep_both",
            Policy::Newest => "newest",
            Policy::PreferLocal => "prefer_local",
            Policy::PreferRemote => "prefer_remote",
            Policy::Ask => "ask",
        }
    }
}

/// La règle de conflit en clair, en nommant la machine qui gagne (`me` : cette machine, `peer` : l'autre).
fn policy_label(p: &str, me: &str, peer: &str) -> String {
    match p {
        "keep_both" => "les deux versions sont gardées".into(),
        "newest" => "la plus récente gagne".into(),
        "prefer_local" => format!("« {me} » gagne (cette machine)"),
        "prefer_remote" => format!("« {peer} » gagne"),
        "ask" => "vous choisissez à chaque fois".into(),
        _ => "?".into(),
    }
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

/// En release, l'exécutable Windows n'a pas de console (pour tourner en arrière-plan sans fenêtre) :
/// on se rattache à celle du terminal qui a lancé la commande pour que `syncfiles status`, etc. s'affichent.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: appel Win32 sans pointeur ; échoue sans effet s'il n'y a pas de console parente.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn main() {
    #[cfg(all(windows, not(debug_assertions)))]
    attach_parent_console();
    let cli = Cli::parse();
    // Commandes d'affichage : se taire si la sortie est fermée (ex. « | head », « | grep -q »)
    // au lieu de paniquer. Le service lui-même (run/start) garde le comportement par défaut de Rust.
    #[cfg(unix)]
    if !matches!(cli.cmd, None | Some(Cmd::Run) | Some(Cmd::Start)) {
        // SAFETY: appelé au démarrage, avant tout autre fil d'exécution.
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        }
    }
    let result = match cli.cmd {
        None | Some(Cmd::Start) => start(&cli),
        Some(Cmd::Stop) => stop(&cli),
        Some(Cmd::Status) => status(&cli),
        Some(Cmd::Open) => open(&cli),
        Some(Cmd::Update { install }) => update(&cli, install),
        Some(Cmd::Autostart { action }) => set_autostart(&cli, action),
        Some(Cmd::Pause { ref dossier }) => set_paused(&cli, dossier, true),
        Some(Cmd::Resume { ref dossier }) => set_paused(&cli, dossier, false),
        Some(Cmd::Versions { ref dossier }) => versions(&cli, dossier),
        Some(Cmd::AutoVersions { action, ref every, max }) => auto_versions(&cli, action, every.as_deref(), max),
        Some(Cmd::Snapshot { ref dossier }) => snapshot(&cli, dossier),
        Some(Cmd::Rollback { ref dossier, ref version, yes }) => rollback(&cli, dossier, version, yes),
        Some(Cmd::Run) => run(&cli),
        Some(Cmd::Device(ref c)) => device_cmd(&cli, c),
        Some(Cmd::Folder(ref c)) => folder_cmd(&cli, c),
        Some(Cmd::Invite(ref c)) => invite_cmd(&cli, c),
        Some(Cmd::Control(ref c)) => control_cmd(&cli, c),
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

// --- Dialogue avec l'instance en cours ------------------------------------------

/// Requête HTTP minimale vers l'interface locale ; renvoie (code, corps).
fn request(ui_port: u16, method: &str, path: &str, body: &str, timeout: Duration) -> Option<(u16, String)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], ui_port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(timeout)).ok()?;
    let req = format!(
        "{method} {path} HTTP/1.0\r\nHost: localhost:{ui_port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).ok()?;
    let resp = String::from_utf8_lossy(&resp);
    let (head, body) = resp.split_once("\r\n\r\n")?;
    let code = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((code, body.to_string()))
}

fn http(ui_port: u16, method: &str, path: &str) -> Option<String> {
    request(ui_port, method, path, "{}", Duration::from_secs(3)).map(|(_, b)| b)
}

/// Appel d'API qui doit réussir : renvoie le JSON, ou l'erreur expliquée par SyncFiles.
fn api(cli: &Cli, method: &str, path: &str, body: Value, timeout: Duration) -> Result<Value> {
    let (code, text) = request(cli.ui_port, method, path, &body.to_string(), timeout)
        .ok_or_else(|| anyhow!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start"))?;
    let json: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code >= 400 {
        bail!("{}", json["error"].as_str().unwrap_or("requête refusée"));
    }
    Ok(json)
}

/// L'état de l'instance en cours, ou `None` si SyncFiles n'est pas lancé.
fn running_state(ui_port: u16) -> Option<Value> {
    http(ui_port, "GET", "/api/state").and_then(|b| serde_json::from_str::<Value>(&b).ok()).filter(|v| v.get("me").is_some())
}

/// Retrouve un dossier par son nom, son identifiant ou son chemin.
fn find_folder(cli: &Cli, query: &str) -> Result<Value> {
    let state = running_state(cli.ui_port).ok_or_else(|| anyhow!("SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start"))?;
    let folders = state["folders"].as_array().cloned().unwrap_or_default();
    let as_path = std::fs::canonicalize(query).ok();
    let found = folders.iter().find(|f| {
        let path = f["path"].as_str().unwrap_or("");
        f["id"] == query
            || f["label"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(query))
            || path == query
            || as_path.as_ref().is_some_and(|p| std::fs::canonicalize(path).ok().as_ref() == Some(p))
    });
    match found {
        Some(f) => Ok(f.clone()),
        None => {
            let names: Vec<&str> = folders.iter().filter_map(|f| f["label"].as_str()).collect();
            if names.is_empty() {
                bail!("Aucun dossier synchronisé pour l'instant");
            }
            bail!("Dossier « {query} » introuvable. Dossiers : {}", names.join(", "))
        }
    }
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

fn update(cli: &Cli, install: bool) -> Result<()> {
    let status = api(cli, "POST", "/api/update/check", serde_json::json!({}), Duration::from_secs(20))?;
    if status["available"] != true {
        println!("SyncFiles est à jour.");
        return Ok(());
    }
    let version = s(&status["latest"]);
    println!("SyncFiles {version} est disponible sur https://github.com/srihane/syncfiles/releases/tag/v{version}");
    if status["installable"] != true {
        println!("Installation manuelle nécessaire sur cette machine.");
    } else if install {
        api(cli, "POST", "/api/update/install", serde_json::json!({ "version": version }), Duration::from_secs(240))?;
        println!("Mise à jour installée. Redémarrage de SyncFiles…");
    } else {
        println!("Pour l’installer, lancez syncfiles update --install.");
    }
    Ok(())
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
    if s["update"]["available"] == true {
        println!("  SyncFiles {} est disponible (syncfiles update).", str_of(&s["update"]["latest"]));
    }
    println!("  Machine   : {} ({})", str_of(&s["me"]["name"]), str_of(&s["me"]["id"]));
    if let Some(addr) = s["me"]["address"].as_str() {
        println!("  Adresse   : {addr}");
    }
    println!("  Démarrage : {autostart}");
    println!("  Versions  : {}", versions_line(&s));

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
        let (files, bytes) = if st["state"] == "scanning" && !f["paused"].as_bool().unwrap_or(false) {
            (&st["scan_files"], &st["scan_bytes"])
        } else {
            (&st["files"], &st["bytes"])
        };
        println!(
            "      {state} · {} fichiers · {}{}",
            files.as_u64().unwrap_or(0),
            human_bytes(bytes.as_u64().unwrap_or(0)),
            if links.is_empty() { String::new() } else { format!(" · avec {}", links.join(", ")) }
        );
    }

    let devices = s["devices"].as_array().cloned().unwrap_or_default();
    println!("\nMachines ({})", devices.len());
    for d in &devices {
        print_device(d);
    }
    print_requests(&s);
    let conflicts = s["conflicts"].as_array().map_or(0, |c| c.len());
    if conflicts > 0 {
        println!("\n⚠ {conflicts} conflit(s) à résoudre dans l'interface : syncfiles open");
    }
    Ok(())
}

fn set_paused(cli: &Cli, query: &str, paused: bool) -> Result<()> {
    let f = find_folder(cli, query)?;
    let id = f["id"].as_str().unwrap_or("");
    api(cli, "POST", &format!("/api/folders/{id}"), serde_json::json!({ "paused": paused }), Duration::from_secs(5))?;
    let label = f["label"].as_str().unwrap_or("");
    if paused {
        println!("Synchro de « {label} » en pause.");
    } else {
        println!("Synchro de « {label} » reprise : les changements sont envoyés aux autres machines.");
    }
    Ok(())
}

/// « 15m », « 90min », « 1h », « 2 h », « 1j », « 1d » ou un nombre de minutes.
fn parse_every(text: &str) -> Result<u32> {
    let t = text.trim().to_lowercase().replace(' ', "");
    let split = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let n: u32 = num.parse().map_err(|_| anyhow!("Fréquence invalide : {text} (ex. 30m, 1h, 1j)"))?;
    let minutes = match unit {
        "" | "m" | "min" | "mn" | "minute" | "minutes" => n,
        "h" | "heure" | "heures" => n * 60,
        "j" | "d" | "jour" | "jours" | "day" | "days" => n * 1440,
        _ => bail!("Fréquence invalide : {text} (ex. 30m, 1h, 1j)"),
    };
    if !(5..=7 * 1440).contains(&minutes) {
        bail!("Fréquence entre 5 minutes et 168 heures (7 jours)");
    }
    Ok(minutes)
}

fn every_label(minutes: u64) -> String {
    match minutes {
        60 => "chaque heure".into(),
        m if m % 60 == 0 => format!("toutes les {} heures", m / 60),
        m => format!("toutes les {m} minutes"),
    }
}

fn versions_line(s: &Value) -> String {
    let v = &s["versions"];
    if v["enabled"].as_bool() == Some(true) {
        format!(
            "activées, {}, {} au maximum par dossier",
            every_label(v["every_minutes"].as_u64().unwrap_or(60)),
            v["max_versions"].as_u64().unwrap_or(2)
        )
    } else {
        "désactivées".into()
    }
}

fn auto_versions(cli: &Cli, action: Option<OnOff>, every: Option<&str>, max: Option<u32>) -> Result<()> {
    let st = state(cli)?;
    let every = every.map(parse_every).transpose()?;
    let enabled = match action {
        Some(OnOff::On) => true,
        Some(OnOff::Off) => false,
        None if every.is_some() || max.is_some() => st["versions"]["enabled"].as_bool() == Some(true),
        None => {
            println!("Versions automatiques : {}", versions_line(&st));
            println!("  Activer : syncfiles auto-versions on --every 1h --max 2   ·   Couper : syncfiles auto-versions off");
            return Ok(());
        }
    };
    api(cli, "POST", "/api/settings/versions", serde_json::json!({ "enabled": enabled, "every_minutes": every, "max_versions": max }), SHORT)?;
    println!("Versions automatiques : {}", versions_line(&state(cli)?));
    if !enabled {
        println!("Les versions déjà enregistrées restent disponibles (syncfiles versions <dossier>) et expirent normalement.");
    }
    Ok(())
}

fn format_time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|t| t.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "auto" => "automatique",
        "manual" => "manuel",
        "before-restore" => "avant restauration",
        _ => "",
    }
}

fn version_list(cli: &Cli, folder_id: &str) -> Result<(Vec<Value>, u64)> {
    let v = api(cli, "GET", &format!("/api/folders/{folder_id}/versions"), Value::Null, Duration::from_secs(30))?;
    Ok((v["versions"].as_array().cloned().unwrap_or_default(), v["disk_usage"].as_u64().unwrap_or(0)))
}

fn versions(cli: &Cli, query: &str) -> Result<()> {
    let f = find_folder(cli, query)?;
    let (list, usage) = version_list(cli, f["id"].as_str().unwrap_or(""))?;
    println!("Points de restauration de « {} » — {} utilisés, conservés {} jours", f["label"].as_str().unwrap_or(""), human_bytes(usage), f["snapshot_days"]);
    if list.is_empty() {
        println!("  aucun pour l'instant. Créer un point : syncfiles snapshot {query}   ·   Points automatiques : syncfiles auto-versions on --every 1h --max 2");
    }
    for (i, v) in list.iter().enumerate() {
        println!(
            "  {:>2}. {}   {:<19} {:>6} fichiers  {:>9}   ({})",
            i + 1,
            format_time(v["time"].as_i64().unwrap_or(0)),
            kind_label(v["kind"].as_str().unwrap_or("")),
            v["files"].as_u64().unwrap_or(0),
            human_bytes(v["bytes"].as_u64().unwrap_or(0)),
            v["id"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

fn snapshot(cli: &Cli, query: &str) -> Result<()> {
    let f = find_folder(cli, query)?;
    println!("Création du point de restauration…");
    let r = api(cli, "POST", &format!("/api/folders/{}/versions", f["id"].as_str().unwrap_or("")), Value::Null, Duration::from_secs(3600))?;
    let v = &r["version"];
    println!("Point créé : {} ({} fichiers, {})", format_time(v["time"].as_i64().unwrap_or(0)), v["files"], human_bytes(v["bytes"].as_u64().unwrap_or(0)));
    Ok(())
}

fn rollback(cli: &Cli, query: &str, version: &str, yes: bool) -> Result<()> {
    let f = find_folder(cli, query)?;
    let (fid, label) = (f["id"].as_str().unwrap_or("").to_string(), f["label"].as_str().unwrap_or("").to_string());
    let (list, _) = version_list(cli, &fid)?;
    let chosen = match version.parse::<usize>() {
        Ok(n) if n >= 1 && n <= list.len() => list[n - 1].clone(),
        _ => list.iter().find(|v| v["id"] == version).cloned().ok_or_else(|| anyhow!("Version « {version} » introuvable : voir syncfiles versions {query}"))?,
    };
    let vid = chosen["id"].as_str().unwrap_or("");
    let diff = api(cli, "GET", &format!("/api/folders/{fid}/versions/{vid}/diff"), Value::Null, Duration::from_secs(600))?;
    let list_of = |k: &str| diff[k].as_array().cloned().unwrap_or_default();
    let (restore, replace, delete) = (list_of("restore"), list_of("replace"), list_of("delete"));

    println!("Rembobiner « {label} » au {} :", format_time(chosen["time"].as_i64().unwrap_or(0)));
    for (title, items) in [("recréés", &restore), ("remplacés", &replace), ("supprimés", &delete)] {
        println!("  {:>5} fichier(s) {title}", items.len());
        for p in items.iter().take(8) {
            println!("          {}", p.as_str().unwrap_or(""));
        }
        if items.len() > 8 {
            println!("          … et {} autre(s)", items.len() - 8);
        }
    }
    if restore.is_empty() && replace.is_empty() && delete.is_empty() {
        println!("Le dossier est déjà dans cet état : rien à faire.");
        return Ok(());
    }
    println!("La synchro de ce dossier sera mise en pause et un point « avant restauration » sera créé pour pouvoir annuler.");
    if !yes {
        print!("Continuer ? [o/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "o" | "oui" | "y" | "yes") {
            println!("Annulé.");
            return Ok(());
        }
    }
    let r = api(cli, "POST", &format!("/api/folders/{fid}/versions/{vid}/restore"), Value::Null, Duration::from_secs(3600))?;
    println!("Restauré : {} fichier(s) écrit(s), {} supprimé(s).", r["written"], r["deleted"]);
    println!("La synchro de « {label} » est en pause : les autres machines n'ont pas changé.");
    println!("Vérifiez le dossier, puis envoyez cette version aux autres : syncfiles resume \"{label}\"");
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
    // L'ancienne instance répond d'abord au navigateur, puis libère ses ports.
    if std::env::var_os("SYNCFILES_RESTART").is_some() {
        wait_until(Duration::from_secs(15), || running_state(cli.ui_port).is_none());
    }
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


// --- Machines, dossiers, invitations, prise de main ----------------------------------

const NOT_RUNNING: &str = "SyncFiles n'est pas lancé. Lancez-le avec : syncfiles start";

fn state(cli: &Cli) -> Result<Value> {
    running_state(cli.ui_port).ok_or_else(|| anyhow!(NOT_RUNNING))
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// Identifiant sans tirets ni espaces, en majuscules, pour comparer un début d'identifiant.
fn id_key(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase()
}

/// Encode un segment d'URL (identifiants, chemins).
fn enc(v: &str) -> String {
    let mut out = String::new();
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Retrouve une entrée par nom (sans tenir compte de la casse), identifiant, ou début d'identifiant (4 caractères min.).
fn find_by<'a>(items: &'a [Value], query: &str, id_field: &str, name_field: &str) -> Result<Option<&'a Value>> {
    if let Some(x) = items.iter().find(|x| s(&x[id_field]) == query || s(&x[name_field]).eq_ignore_ascii_case(query)) {
        return Ok(Some(x));
    }
    let q = id_key(query);
    if q.len() < 4 {
        return Ok(None);
    }
    let found: Vec<&Value> = items.iter().filter(|x| id_key(s(&x[id_field])).starts_with(&q)).collect();
    match found.len() {
        0 => Ok(None),
        1 => Ok(Some(found[0])),
        _ => bail!("Plusieurs machines correspondent à « {query} » : précisez l'identifiant"),
    }
}

/// Une machine associée, par nom ou identifiant.
fn find_device(st: &Value, query: &str) -> Result<Value> {
    let devices = arr(&st["devices"]);
    if let Some(d) = find_by(&devices, query, "id", "name")? {
        return Ok(d.clone());
    }
    let names: Vec<&str> = devices.iter().map(|d| s(&d["name"])).collect();
    if names.is_empty() {
        bail!("Aucune machine associée. Associez-en une : syncfiles device pair <nom|adresse>");
    }
    bail!("Machine « {query} » introuvable. Machines associées : {}", names.join(", "))
}

fn print_device(d: &Value) {
    let online = d["online"].as_bool() == Some(true);
    let mut extra = Vec::new();
    if d["forgotten"].as_bool() == Some(true) {
        extra.push("ne reconnaît plus cette machine : syncfiles device pair".to_string());
    } else if !online {
        extra.push("hors ligne".into());
    }
    match s(&d["control_out"]) {
        "granted" => extra.push("vous avez la main".into()),
        "pending" => extra.push("prise de main demandée".into()),
        _ => {}
    }
    match s(&d["control_in"]) {
        "granted" => extra.push("elle a la main ici".into()),
        "pending" => extra.push("demande à prendre la main".into()),
        _ => {}
    }
    println!(
        "  {} {:<20} {}  {}{}",
        if online { "●" } else { "○" },
        s(&d["name"]),
        s(&d["id"]),
        d["address"].as_str().unwrap_or(""),
        if extra.is_empty() { String::new() } else { format!("  ({})", extra.join(", ")) }
    );
}

/// Demandes en attente sur cette machine, avec la commande pour y répondre.
fn print_requests(st: &Value) {
    let mut lines = Vec::new();
    for p in arr(&st["pairings"]) {
        if p["incoming"].as_bool() == Some(true) {
            lines.push(format!(
                "  Association demandée par « {} » ({}) — code {}\n      → syncfiles device accept \"{}\" --code {}   |   syncfiles device refuse \"{}\"",
                s(&p["name"]), s(&p["address"]), s(&p["code"]), s(&p["name"]), s(&p["code"]).replace(' ', ""), s(&p["name"])
            ));
        } else {
            lines.push(format!("  Association en attente de « {} » — code {}", s(&p["name"]), s(&p["code"])));
        }
    }
    for d in arr(&st["devices"]) {
        if s(&d["control_in"]) == "pending" {
            lines.push(format!(
                "  « {} » demande à prendre la main sur cette machine\n      → syncfiles control accept \"{}\"   |   syncfiles control refuse \"{}\"",
                s(&d["name"]), s(&d["name"]), s(&d["name"])
            ));
        }
    }
    for i in arr(&st["invitations"]) {
        lines.push(format!(
            "  « {} » partage le dossier « {} » (conflits : {})\n      → syncfiles invite accept \"{}\" --path <chemin>   |   syncfiles invite refuse \"{}\"",
            s(&i["device_name"]), s(&i["label"]), policy_label(s(&i["policy"]), s(&st["me"]["name"]), s(&i["device_name"])), s(&i["label"]), s(&i["label"])
        ));
    }
    if !lines.is_empty() {
        println!("\nEn attente de votre réponse ({})", lines.len());
        for l in lines {
            println!("{l}");
        }
    }
}

fn confirm(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("Confirmation impossible hors d'un terminal : ajoutez --yes");
    }
    print!("{question} [o/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "o" | "oui" | "y" | "yes"))
}

const SHORT: Duration = Duration::from_secs(10);

fn device_cmd(cli: &Cli, c: &DeviceCmd) -> Result<()> {
    match c {
        DeviceCmd::List => {
            let st = state(cli)?;
            println!("Cette machine : {} ({})  {}", s(&st["me"]["name"]), s(&st["me"]["id"]), s(&st["me"]["address"]));
            let devices = arr(&st["devices"]);
            println!("\nMachines associées ({})", devices.len());
            if devices.is_empty() {
                println!("  aucune — syncfiles device pair <nom|identifiant|adresse>");
            }
            devices.iter().for_each(print_device);
            let near = arr(&st["discovered"]);
            println!("\nÀ proximité, non associées ({})", near.len());
            for d in &near {
                println!("  · {:<20} {}  {}", s(&d["name"]), s(&d["id"]), s(&d["address"]));
            }
            print_requests(&st);
            Ok(())
        }
        DeviceCmd::Pair { machine, no_wait } => device_pair(cli, machine, *no_wait),
        DeviceCmd::Desktop { machine, with, id, user } => {
            let d = find_device(&state(cli)?, machine)?;
            let r = api(
                cli,
                "POST",
                &format!("/api/devices/{}/desktop", enc(s(&d["id"]))),
                serde_json::json!({ "method": with.api(), "rustdesk_id": id, "user": user }),
                Duration::from_secs(20),
            )?;
            if let Some(cmd) = r["command"].as_str() {
                // SSH : on lance directement la connexion dans ce terminal.
                println!("{cmd}");
                let mut parts = cmd.split_whitespace();
                let status = Command::new(parts.next().unwrap_or("ssh")).args(parts).status();
                match status {
                    Ok(st) if !st.success() => std::process::exit(st.code().unwrap_or(1)),
                    Ok(_) => {}
                    Err(_) => bail!("La commande ssh est introuvable sur cette machine. À taper ailleurs : {cmd}"),
                }
            } else {
                println!("{}", s(&r["message"]));
            }
            Ok(())
        }
        DeviceCmd::Accept { machine, code, yes } => {
            let st = state(cli)?;
            let incoming: Vec<Value> = arr(&st["pairings"]).into_iter().filter(|p| p["incoming"].as_bool() == Some(true)).collect();
            let p = find_by(&incoming, machine, "device_id", "name")?
                .ok_or_else(|| anyhow!("Aucune demande d'association de « {machine} ». Voir : syncfiles device list"))?;
            let expected = id_key(s(&p["code"]));
            println!("Demande de « {} » ({}) — code {}", s(&p["name"]), s(&p["address"]), s(&p["code"]));
            match code {
                Some(c) if id_key(c) != expected => bail!("Le code ne correspond pas ({c} ≠ {}) : demande non acceptée", s(&p["code"])),
                Some(_) => {}
                None if *yes => {}
                None => {
                    if !confirm("Le même code s'affiche-t-il sur l'autre machine ?")? {
                        println!("Non acceptée. Pour refuser : syncfiles device refuse \"{}\"", s(&p["name"]));
                        return Ok(());
                    }
                }
            }
            api(cli, "POST", &format!("/api/pairings/{}", enc(s(&p["device_id"]))), serde_json::json!({ "accept": true }), SHORT)?;
            println!("« {} » est associée.", s(&p["name"]));
            Ok(())
        }
        DeviceCmd::Refuse { machine } => {
            let st = state(cli)?;
            let incoming: Vec<Value> = arr(&st["pairings"]).into_iter().filter(|p| p["incoming"].as_bool() == Some(true)).collect();
            let p = find_by(&incoming, machine, "device_id", "name")?.ok_or_else(|| anyhow!("Aucune demande d'association de « {machine} »"))?;
            api(cli, "POST", &format!("/api/pairings/{}", enc(s(&p["device_id"]))), serde_json::json!({ "accept": false }), SHORT)?;
            println!("Demande de « {} » refusée.", s(&p["name"]));
            Ok(())
        }
        DeviceCmd::Remove { machine } => {
            let d = find_device(&state(cli)?, machine)?;
            api(cli, "DELETE", &format!("/api/devices/{}", enc(s(&d["id"]))), Value::Null, SHORT)?;
            println!("« {} » retirée. Aucun fichier n'a été supprimé.", s(&d["name"]));
            Ok(())
        }
    }
}

fn device_pair(cli: &Cli, machine: &str, no_wait: bool) -> Result<()> {
    let st = state(cli)?;
    let known: Vec<Value> = arr(&st["devices"]).into_iter().chain(arr(&st["discovered"])).collect();
    let body = match find_by(&known, machine, "id", "name")? {
        Some(d) => serde_json::json!({ "device_id": s(&d["id"]) }),
        None => serde_json::json!({ "address": machine }),
    };
    let before: Vec<String> = arr(&st["devices"]).iter().filter(|d| d["forgotten"].as_bool() != Some(true)).map(|d| s(&d["id"]).to_string()).collect();
    api(cli, "POST", "/api/devices/pair", body, Duration::from_secs(30))?;
    println!("Demande envoyée.");
    let mut shown: Option<(String, String)> = None;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        let st = state(cli)?;
        let pending = arr(&st["pairings"]).into_iter().find(|p| p["incoming"].as_bool() != Some(true));
        if let Some(p) = &pending {
            if shown.is_none() {
                println!("Code : {}   (doit être identique sur « {} »)", s(&p["code"]), s(&p["name"]));
                println!("Sur l'autre machine : syncfiles device accept \"{}\" --code {}", s(&st["me"]["name"]), s(&p["code"]).replace(' ', ""));
                if no_wait {
                    return Ok(());
                }
                println!("En attente de l'acceptation… (Ctrl+C pour arrêter d'attendre)");
                shown = Some((s(&p["device_id"]).to_string(), s(&p["name"]).to_string()));
            }
        } else if let Some((id, name)) = &shown {
            let ok = arr(&st["devices"]).iter().any(|d| s(&d["id"]) == id && d["forgotten"].as_bool() != Some(true));
            if ok {
                println!("« {name} » est associée.");
                return Ok(());
            }
            bail!("Association refusée ou abandonnée par « {name} »");
        } else if start.elapsed() > Duration::from_secs(3) {
            // Déjà connue de l'autre côté : l'association se fait sans demande.
            if let Some(d) = arr(&st["devices"]).iter().find(|d| !before.contains(&s(&d["id"]).to_string()) && d["forgotten"].as_bool() != Some(true)) {
                println!("« {} » est associée.", s(&d["name"]));
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    bail!("Pas de réponse après 5 minutes")
}

fn folder_cmd(cli: &Cli, c: &FolderCmd) -> Result<()> {
    match c {
        FolderCmd::List => {
            let st = state(cli)?;
            let folders = arr(&st["folders"]);
            if folders.is_empty() {
                println!("Aucun dossier synchronisé. Ajoutez-en un : syncfiles folder add <chemin>");
            }
            for f in &folders {
                println!("{}  —  {}{}", s(&f["label"]), s(&f["path"]), if f["paused"].as_bool() == Some(true) { "  (en pause)" } else { "" });
                println!("    identifiant : {}", s(&f["id"]));
                for l in arr(&f["links"]) {
                    let state = if l["accepted"].as_bool() == Some(true) { format!("en cas de conflit : {}", policy_label(s(&l["policy"]), s(&st["me"]["name"]), s(&l["name"]))) } else { "invitation en attente".into() };
                    println!("    {} {:<20} {state}", if l["online"].as_bool() == Some(true) { "●" } else { "○" }, s(&l["name"]));
                }
            }
            Ok(())
        }
        FolderCmd::Add { chemin, name, share, policy, versions_dir } => {
            let st = state(cli)?;
            let mut shares = Vec::new();
            for m in share {
                let d = find_device(&st, m)?;
                shares.push(serde_json::json!({ "device_id": s(&d["id"]), "policy": policy.api() }));
            }
            let path = absolute(chemin);
            let r = api(
                cli,
                "POST",
                "/api/folders",
                serde_json::json!({ "label": name.clone().unwrap_or_default(), "path": path, "shares": shares, "snapshot_dir": versions_dir.clone().unwrap_or_default() }),
                Duration::from_secs(60),
            )?;
            println!("Dossier ajouté : {path} (identifiant {})", s(&r["id"]));
            if !share.is_empty() {
                println!("Invitation envoyée à : {}", share.join(", "));
            }
            Ok(())
        }
        FolderCmd::Share { dossier, machine, policy, place } => {
            let f = find_folder(cli, dossier)?;
            let st = state(cli)?;
            let d = find_device(&st, machine)?;
            let (fid, did) = (s(&f["id"]), s(&d["id"]));
            api(cli, "POST", &format!("/api/folders/{fid}/share"), serde_json::json!({ "device_id": did, "policy": policy.api() }), SHORT)?;
            println!("« {} » partagé avec « {} » (conflits : {}).", s(&f["label"]), s(&d["name"]), policy_label(policy.api(), s(&st["me"]["name"]), s(&d["name"])));
            match place {
                Some(p) => {
                    api(cli, "POST", &format!("/api/devices/{}/accept", enc(did)), serde_json::json!({ "folder_id": fid, "path": p }), Duration::from_secs(70))?;
                    println!("Accepté sur « {} » dans {p}.", s(&d["name"]));
                }
                None if s(&d["control_out"]) == "granted" => {
                    println!("Vous avez la main : choisissez l'emplacement là-bas avec");
                    println!("  syncfiles control place \"{}\" \"{}\" <chemin>", s(&d["name"]), s(&f["label"]));
                }
                None => println!("L'autre machine doit accepter l'invitation (ou prenez la main : syncfiles control request \"{}\").", s(&d["name"])),
            }
            Ok(())
        }
        FolderCmd::Unshare { dossier, machine } => {
            let f = find_folder(cli, dossier)?;
            let d = find_device(&state(cli)?, machine)?;
            api(cli, "POST", &format!("/api/folders/{}/unshare", s(&f["id"])), serde_json::json!({ "device_id": s(&d["id"]) }), SHORT)?;
            println!("« {} » n'est plus partagé avec « {} ». Les fichiers restent des deux côtés.", s(&f["label"]), s(&d["name"]));
            Ok(())
        }
        FolderCmd::Remove { dossier } => {
            let f = find_folder(cli, dossier)?;
            api(cli, "DELETE", &format!("/api/folders/{}", s(&f["id"])), Value::Null, SHORT)?;
            println!("Synchro de « {} » arrêtée. Les fichiers restent sur le disque.", s(&f["label"]));
            Ok(())
        }
    }
}

/// Chemin local complet (les chemins relatifs partent du dossier courant ; « ~ » est laissé à SyncFiles).
fn absolute(p: &str) -> String {
    let path = Path::new(p);
    if p.starts_with('~') || path.is_absolute() {
        return p.to_string();
    }
    std::env::current_dir().map(|d| d.join(path).to_string_lossy().to_string()).unwrap_or_else(|_| p.to_string())
}

fn find_invitation(st: &Value, dossier: &str, from: Option<&str>) -> Result<Value> {
    let invitations = arr(&st["invitations"]);
    let from_id = match from {
        Some(m) => Some(s(&find_device(st, m)?["id"]).to_string()),
        None => None,
    };
    let found: Vec<&Value> = invitations
        .iter()
        .filter(|i| s(&i["label"]).eq_ignore_ascii_case(dossier) || s(&i["folder_id"]) == dossier)
        .filter(|i| from_id.as_deref().is_none_or(|id| s(&i["device_id"]) == id))
        .collect();
    match found.len() {
        1 => Ok(found[0].clone()),
        0 if invitations.is_empty() => bail!("Aucune invitation en attente"),
        0 => {
            let names: Vec<String> = invitations.iter().map(|i| format!("« {} » de {}", s(&i["label"]), s(&i["device_name"]))).collect();
            bail!("Invitation « {dossier} » introuvable. En attente : {}", names.join(", "))
        }
        _ => bail!("Plusieurs machines partagent « {dossier} » : précisez --from <machine>"),
    }
}

fn invite_cmd(cli: &Cli, c: &InviteCmd) -> Result<()> {
    match c {
        InviteCmd::List => {
            let st = state(cli)?;
            let inv = arr(&st["invitations"]);
            if inv.is_empty() {
                println!("Aucune invitation en attente.");
            }
            for i in &inv {
                println!(
                    "  « {} » de « {} » — conflits : {}   (identifiant {})",
                    s(&i["label"]), s(&i["device_name"]), policy_label(s(&i["policy"]), s(&st["me"]["name"]), s(&i["device_name"])), s(&i["folder_id"])
                );
            }
            Ok(())
        }
        InviteCmd::Accept { dossier, path, from, policy } => {
            let st = state(cli)?;
            let i = find_invitation(&st, dossier, from.as_deref())?;
            let path = path.as_deref().map(absolute).unwrap_or_else(|| format!("~/{}", s(&i["label"])));
            let mut body = serde_json::json!({ "device_id": s(&i["device_id"]), "folder_id": s(&i["folder_id"]), "path": path });
            if let Some(p) = policy {
                body["policy"] = p.api().into();
            }
            api(cli, "POST", "/api/invitations/accept", body, Duration::from_secs(60))?;
            println!("« {} » accepté : enregistré dans {path}.", s(&i["label"]));
            Ok(())
        }
        InviteCmd::Refuse { dossier, from } => {
            let st = state(cli)?;
            let i = find_invitation(&st, dossier, from.as_deref())?;
            api(cli, "POST", "/api/invitations/decline", serde_json::json!({ "device_id": s(&i["device_id"]), "folder_id": s(&i["folder_id"]) }), SHORT)?;
            println!("Invitation « {} » refusée.", s(&i["label"]));
            Ok(())
        }
    }
}

fn control_cmd(cli: &Cli, c: &ControlCmd) -> Result<()> {
    let st = state(cli)?;
    let dev = |m: &str| find_device(&st, m);
    let path = |d: &Value, tail: &str| format!("/api/devices/{}/{tail}", enc(s(&d["id"])));
    match c {
        ControlCmd::Code => {
            let r = api(cli, "POST", "/api/control/code", Value::Null, SHORT)?;
            let until = chrono::DateTime::from_timestamp(r["expires"].as_i64().unwrap_or(0), 0)
                .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
                .unwrap_or_default();
            println!("Code de prise de main : {}", s(&r["code"]));
            println!("Valable une seule fois, jusqu'à {until}. Sur l'autre machine :");
            println!("  syncfiles control request \"{}\" --code {}", s(&st["me"]["name"]), s(&r["code"]));
            Ok(())
        }
        ControlCmd::Request { machine, code, no_wait } => {
            let d = dev(machine)?;
            let name = s(&d["name"]).to_string();
            if s(&d["control_out"]) == "granted" {
                println!("Vous avez déjà la main sur « {name} ».");
                return Ok(());
            }
            api(cli, "POST", &path(&d, "control"), serde_json::json!({ "code": code }), SHORT)?;
            if *no_wait {
                println!("Demande envoyée à « {name} ». Suivi : syncfiles control status");
                return Ok(());
            }
            if code.is_none() {
                println!("Demande envoyée. Sur « {name} » : syncfiles control accept \"{}\"  (ou bouton « Accepter » dans l'interface)", s(&st["me"]["name"]));
                println!("En attente de la réponse… (Ctrl+C pour arrêter d'attendre)");
            }
            let id = s(&d["id"]).to_string();
            let mut result = "pending".to_string();
            wait_until(Duration::from_secs(if code.is_some() { 20 } else { 300 }), || {
                result = running_state(cli.ui_port)
                    .and_then(|st| arr(&st["devices"]).into_iter().find(|x| s(&x["id"]) == id))
                    .map(|x| s(&x["control_out"]).to_string())
                    .unwrap_or_else(|| "none".into());
                result != "pending"
            });
            match result.as_str() {
                "granted" => {
                    println!("Vous avez la main sur « {name} ».");
                    println!("  Parcourir   : syncfiles control browse \"{name}\" \"~\"");
                    println!("  Emplacement : syncfiles control place \"{name}\" <dossier> <chemin-là-bas>");
                    println!("  Terminer    : syncfiles control end \"{name}\"");
                    Ok(())
                }
                "none" if code.is_some() => bail!("Code refusé par « {name} » (incorrect, expiré ou déjà utilisé)"),
                "none" => bail!("« {name} » a refusé la prise de main"),
                _ => bail!("Pas de réponse de « {name} ». La demande reste en attente : syncfiles control status"),
            }
        }
        ControlCmd::Accept { machine } | ControlCmd::Refuse { machine } => {
            let accept = matches!(c, ControlCmd::Accept { .. });
            let d = dev(machine)?;
            api(cli, "POST", &path(&d, "control/respond"), serde_json::json!({ "accept": accept }), SHORT)?;
            if accept {
                println!("« {} » a la main : elle peut parcourir vos dossiers, choisir où enregistrer ses partages et les mettre en pause.", s(&d["name"]));
                println!("Pour la lui retirer : syncfiles control end \"{}\"", s(&d["name"]));
            } else {
                println!("Prise de main refusée à « {} ».", s(&d["name"]));
            }
            Ok(())
        }
        ControlCmd::End { machine } => {
            let d = dev(machine)?;
            api(cli, "DELETE", &path(&d, "control"), Value::Null, SHORT)?;
            println!("Prise de main terminée avec « {} ».", s(&d["name"]));
            Ok(())
        }
        ControlCmd::Status => {
            let mut any = false;
            for d in arr(&st["devices"]) {
                let (o, i) = (s(&d["control_out"]), s(&d["control_in"]));
                let name = s(&d["name"]);
                for line in [
                    (o == "granted").then(|| format!("  Vous avez la main sur « {name} »")),
                    (o == "pending").then(|| format!("  Demande en attente de réponse de « {name} »")),
                    (i == "granted").then(|| format!("  « {name} » a la main sur cette machine")),
                    (i == "pending").then(|| format!("  « {name} » demande la main → syncfiles control accept \"{name}\"")),
                ]
                .into_iter()
                .flatten()
                {
                    println!("{line}");
                    any = true;
                }
            }
            if !any {
                println!("Aucune prise de main en cours.");
            }
            Ok(())
        }
        ControlCmd::Browse { machine, chemin } => {
            let d = dev(machine)?;
            let q = chemin.as_deref().unwrap_or("");
            let r = api(cli, "GET", &format!("{}?path={}", path(&d, "browse"), enc(q)), Value::Null, Duration::from_secs(35))?;
            println!("« {} » : {}", s(&d["name"]), s(&r["path"]));
            if let Some(parent) = r["parent"].as_str() {
                println!("  ..   {parent}");
            }
            let dirs = arr(&r["dirs"]);
            if dirs.is_empty() {
                println!("  (aucun sous-dossier)");
            }
            for x in &dirs {
                println!("  {}/", s(&x["name"]));
            }
            let drives = arr(&r["drives"]);
            if drives.len() > 1 {
                println!("Disques :");
                for x in &drives {
                    println!("  {:<20} {}", s(&x["name"]), s(&x["path"]));
                }
            }
            Ok(())
        }
        ControlCmd::Place { machine, dossier, chemin } => {
            let d = dev(machine)?;
            let f = find_folder(cli, dossier)?;
            api(cli, "POST", &path(&d, "accept"), serde_json::json!({ "folder_id": s(&f["id"]), "path": chemin }), Duration::from_secs(70))?;
            println!("« {} » est enregistré sur « {} » dans {chemin}. La synchro démarre.", s(&f["label"]), s(&d["name"]));
            Ok(())
        }
        ControlCmd::Pause { machine, dossier } | ControlCmd::Resume { machine, dossier } => {
            let paused = matches!(c, ControlCmd::Pause { .. });
            let d = dev(machine)?;
            let f = find_folder(cli, dossier)?;
            api(cli, "POST", &path(&d, "pause"), serde_json::json!({ "folder_id": s(&f["id"]), "paused": paused }), Duration::from_secs(35))?;
            println!("« {} » {} sur « {} ».", s(&f["label"]), if paused { "mis en pause" } else { "repris" }, s(&d["name"]));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_every;

    #[test]
    fn every_durations() {
        assert_eq!(parse_every("1h").unwrap(), 60);
        assert_eq!(parse_every("30m").unwrap(), 30);
        assert_eq!(parse_every("2 h").unwrap(), 120);
        assert_eq!(parse_every("1j").unwrap(), 1440);
        assert_eq!(parse_every("90").unwrap(), 90);
        assert_eq!(parse_every("5m").unwrap(), 5);
        assert!(parse_every("4m").is_err());
        assert!(parse_every("169h").is_err());
        assert!(parse_every("abc").is_err());
    }
}
