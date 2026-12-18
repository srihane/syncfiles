//! Deux nœuds complets dans le même processus : appairage, partage, synchro et conflits.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use syncfiles::config::ConflictPolicy;
use syncfiles::{App, Options};

async fn node(home: &Path) -> Arc<App> {
    App::start(Options { home: home.to_path_buf(), ui_port: 0, sync_port: 0, open_browser: false, mdns: false, ui: false })
        .await
        .unwrap()
}

async fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    for _ in 0..300 {
        if cond() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("délai dépassé : {what}");
}

fn read(p: &Path) -> Option<Vec<u8>> {
    std::fs::read(p).ok()
}

fn conflict_copies(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".sync-conflict-"))
        .collect()
}

async fn set_paused(apps: &[&Arc<App>], folder: &str, paused: bool) {
    for a in apps {
        a.update_folder(folder, None, Some(paused), None).unwrap();
    }
    // Laisser passer un éventuel scan en cours.
    tokio::time::sleep(Duration::from_millis(1500)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pair_share_sync_and_conflicts() {
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (da, db) = (tmp.path().join("A"), tmp.path().join("B"));

    // --- Appairage --------------------------------------------------------
    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("demande d'appairage sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    let pa = &a.snapshot()["pairings"][0];
    let pb = &b.snapshot()["pairings"][0];
    assert_eq!(pa["code"], pb["code"], "le code doit être identique des deux côtés");
    b.respond_pairing(&a.identity.id, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(&b.identity.id) && b.peers.lock().contains_key(&a.identity.id)).await;

    // --- Partage initial ---------------------------------------------------
    std::fs::create_dir_all(da.join("sub")).unwrap();
    std::fs::write(da.join("hello.txt"), "bonjour").unwrap();
    let big: Vec<u8> = (0..1_000_000u32).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::write(da.join("sub/big.bin"), &big).unwrap();
    let fid = a.add_folder("Test", da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
    a.share_folder(&fid, &b.identity.id, ConflictPolicy::KeepBoth).unwrap();
    wait_for("invitation sur B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;
    b.accept_invitation(&a.identity.id, &fid, db.to_str().unwrap(), None).await.unwrap();
    wait_for("fichiers reçus sur B", || read(&db.join("hello.txt")).as_deref() == Some(b"bonjour") && read(&db.join("sub/big.bin")) == Some(big.clone())).await;

    // --- Modification et suppression dans les deux sens ---------------------
    std::fs::write(db.join("hello.txt"), "salut depuis B").unwrap();
    wait_for("modif B → A", || read(&da.join("hello.txt")).as_deref() == Some(b"salut depuis B")).await;
    std::fs::remove_file(da.join("sub/big.bin")).unwrap();
    wait_for("suppression A → B", || !db.join("sub/big.bin").exists()).await;

    // --- Conflit « Garder les deux » --------------------------------------
    set_paused(&[&a, &b], &fid, true).await;
    std::fs::write(da.join("hello.txt"), "version A").unwrap();
    std::fs::write(db.join("hello.txt"), "version B (plus récente)").unwrap();
    // Deux écritures si rapprochées peuvent avoir la même date (Linux arrondit à quelques ms) :
    // on rend B nettement plus récente pour que le résultat ne dépende pas du hasard.
    let t = filetime::FileTime::from_unix_time(filetime::FileTime::now().unix_seconds(), 0);
    filetime::set_file_mtime(da.join("hello.txt"), t).unwrap();
    filetime::set_file_mtime(db.join("hello.txt"), filetime::FileTime::from_unix_time(t.unix_seconds() + 2, 0)).unwrap();
    set_paused(&[&a, &b], &fid, false).await;
    wait_for("conflit résolu (garder les deux)", || {
        read(&da.join("hello.txt")) == read(&db.join("hello.txt"))
            && conflict_copies(&da).len() == 1
            && conflict_copies(&db).len() == 1
    })
    .await;
    assert_eq!(read(&da.join("hello.txt")).unwrap(), b"version B (plus r\xc3\xa9cente)");
    let copy = &conflict_copies(&da)[0];
    assert_eq!(read(&da.join(copy)).unwrap(), b"version A");

    // --- Conflit « Me demander » ------------------------------------------
    a.share_folder(&fid, &b.identity.id, ConflictPolicy::Ask).unwrap();
    wait_for("politique propagée", || b.snapshot()["folders"][0]["links"][0]["policy"] == "ask").await;
    set_paused(&[&a, &b], &fid, true).await;
    std::fs::write(da.join("hello.txt"), "choix A").unwrap();
    std::fs::write(db.join("hello.txt"), "choix B").unwrap();
    set_paused(&[&a, &b], &fid, false).await;
    wait_for("conflit en attente sur A", || a.snapshot()["conflicts"].as_array().unwrap().len() == 1).await;
    a.resolve_conflict(&fid, "hello.txt", "local").await.unwrap();
    wait_for("choix de A appliqué sur B", || read(&db.join("hello.txt")).as_deref() == Some(b"choix A")).await;
    wait_for("conflit levé sur B", || b.snapshot()["conflicts"].as_array().unwrap().is_empty()).await;
    assert_eq!(read(&da.join("hello.txt")).as_deref(), Some(&b"choix A"[..]));

    // Changer de règle depuis B doit aussi traiter un conflit déjà en attente.
    set_paused(&[&a, &b], &fid, true).await;
    std::fs::write(da.join("hello.txt"), "A modifié").unwrap();
    std::fs::write(db.join("hello.txt"), "B prioritaire").unwrap();
    set_paused(&[&a, &b], &fid, false).await;
    wait_for("conflit sur les deux machines", || {
        a.snapshot()["conflicts"][0]["peer_id"] == b.identity.id && b.snapshot()["conflicts"][0]["peer_id"] == a.identity.id
    }).await;
    b.update_share(&fid, &a.identity.id, ConflictPolicy::PreferLocal, Some(ConflictPolicy::Ask)).unwrap();
    wait_for("B gagne sans nouvelle modification", || {
        read(&da.join("hello.txt")).as_deref() == Some(b"B prioritaire")
            && a.snapshot()["conflicts"].as_array().unwrap().is_empty()
            && b.snapshot()["conflicts"].as_array().unwrap().is_empty()
    }).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn policy_follows_the_share_in_both_directions_and_after_reconnect() {
    use ConflictPolicy::*;
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (aid, bid) = (&a.identity.id, &b.identity.id);
    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("appairage", || b.snapshot()["pairings"][0]["incoming"] == true).await;
    b.respond_pairing(aid, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(bid)).await;

    let mut ids = Vec::new();
    for label in ["Projet", "Autre"] {
        let da = tmp.path().join("A").join(label);
        let db = tmp.path().join("B").join(label);
        let id = a.add_folder(label, da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
        a.share_folder(&id, bid, Newest).unwrap();
        wait_for("invitation", || b.snapshot()["invitations"][0]["folder_id"] == id).await;
        b.accept_invitation(aid, &id, db.to_str().unwrap(), None).await.unwrap();
        wait_for("partage accepté", || a.config.lock().folder(&id).unwrap().link(bid).unwrap().accepted).await;
        ids.push(id);
    }
    let id = &ids[0];
    let rule = |app: &App, peer: &str, folder: &str| app.config.lock().folder(folder).unwrap().link(peer).unwrap().policy;
    a.update_share(id, bid, PreferLocal, Some(Newest)).unwrap();
    wait_for("priorité à A", || rule(&b, aid, id) == PreferRemote).await;
    assert!(b.update_share(id, aid, Ask, Some(Newest)).is_err(), "fenêtre obsolète");
    b.update_share(id, aid, PreferLocal, Some(PreferRemote)).unwrap();
    wait_for("priorité à B", || rule(&a, bid, id) == PreferRemote).await;

    a.peers.lock()[bid].close.notify_one();
    wait_for("hors ligne", || a.peers.lock().is_empty() && b.peers.lock().is_empty()).await;
    a.update_share(id, bid, KeepBoth, Some(PreferRemote)).unwrap();
    let saved = syncfiles::config::Config::load(&a.opts.home).unwrap();
    assert_eq!(saved.folder(id).unwrap().link(bid).unwrap().policy, KeepBoth);
    assert_eq!(rule(&b, aid, id), PreferLocal);
    b.dial_now.notify_one();
    wait_for("règle transmise à la reconnexion", || rule(&b, aid, id) == KeepBoth).await;
    assert_eq!(rule(&a, bid, id), KeepBoth);
    assert_eq!(rule(&a, bid, &ids[1]), Newest);
    assert_eq!(rule(&b, aid, &ids[1]), Newest);
    a.unshare_folder(id, bid);
    assert!(a.update_share(id, bid, Ask, Some(KeepBoth)).is_err());
    assert!(a.config.lock().folder(id).unwrap().links.is_empty());
}

/// Une machine a oublié l'autre : l'invitation ne peut pas passer tant qu'elles ne sont pas réassociées.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn repair_after_one_side_forgets() {
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (aid, bid) = (a.identity.id.clone(), b.identity.id.clone());

    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("demande d'appairage sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    b.respond_pairing(&aid, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(&bid) && b.peers.lock().contains_key(&aid)).await;

    // B retire A, A croit toujours être associée.
    b.remove_device(&aid);
    a.dial_now.notify_one();
    wait_for("A apprend que B l'a oubliée", || a.snapshot()["devices"][0]["forgotten"] == true).await;

    let da = tmp.path().join("A");
    std::fs::create_dir_all(&da).unwrap();
    let fid = a.add_folder("Test", da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
    a.share_folder(&fid, &bid, ConflictPolicy::KeepBoth).unwrap();

    // Réassociation depuis A : B voit la demande, puis l'invitation.
    a.pair_with_device(&bid).await.unwrap();
    wait_for("demande de réassociation sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    b.respond_pairing(&aid, true).unwrap();
    wait_for("invitation sur B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;
    assert_eq!(a.snapshot()["devices"][0]["forgotten"], false);

    // B oublie A de nouveau, mais cette fois c'est B qui redemande : A, qui la connaît, accepte d'office.
    b.remove_device(&aid);
    wait_for("déconnexion", || !b.peers.lock().contains_key(&aid)).await;
    b.pair_with(&format!("127.0.0.1:{}", a.sync_port())).await.unwrap();
    wait_for("B réassociée", || b.snapshot()["devices"].as_array().unwrap().len() == 1 && b.peers.lock().contains_key(&aid)).await;
    wait_for("invitation renvoyée à B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;
}

/// Le Mac (A) abîme le dossier, le PC (B) reçoit les dégâts puis revient à un point
/// de restauration : à la reprise, la bonne version doit repartir vers le Mac.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rollback_on_receiver_repairs_sender() {
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (da, db) = (tmp.path().join("A"), tmp.path().join("B"));

    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("demande d'appairage sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    b.respond_pairing(&a.identity.id, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(&b.identity.id) && b.peers.lock().contains_key(&a.identity.id)).await;

    std::fs::create_dir_all(da.join("src")).unwrap();
    std::fs::write(da.join("src/main.c"), "int main() { return 0; }").unwrap();
    std::fs::write(da.join("notes.txt"), "à garder").unwrap();
    let fid = a.add_folder("Projet", da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
    a.share_folder(&fid, &b.identity.id, ConflictPolicy::KeepBoth).unwrap();
    wait_for("invitation sur B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;
    b.accept_invitation(&a.identity.id, &fid, db.to_str().unwrap(), None).await.unwrap();
    wait_for("copie sur B", || read(&db.join("notes.txt")).as_deref() == Some("à garder".as_bytes())).await;

    // Point de restauration sur le PC, quand tout va bien.
    let good = b.create_snapshot(&fid, "manual").await.unwrap().expect("point créé");

    // Le Mac corrompt un fichier et en supprime un autre ; le PC suit.
    std::fs::write(da.join("src/main.c"), "\0\0\0 corrompu").unwrap();
    std::fs::remove_file(da.join("notes.txt")).unwrap();
    wait_for("dégâts reçus sur B", || {
        read(&db.join("src/main.c")).as_deref() == Some(&b"\0\0\0 corrompu"[..]) && !db.join("notes.txt").exists()
    })
    .await;

    // Récupérer la bonne version ailleurs sur le PC : le dossier synchronisé et le Mac ne bougent pas.
    assert!(b.export_snapshot(&fid, &good.id, db.join("dedans").to_str().unwrap()).await.is_err(), "refus dans le dossier synchronisé");
    let out = tmp.path().join("récupéré");
    let (_, report) = b.export_snapshot(&fid, &good.id, out.to_str().unwrap()).await.unwrap();
    assert_eq!(report.written, 2);
    assert_eq!(read(&out.join("src/main.c")).as_deref(), Some(&b"int main() { return 0; }"[..]));
    assert_eq!(read(&out.join("notes.txt")).as_deref(), Some("à garder".as_bytes()));
    assert!(b.export_snapshot(&fid, &good.id, out.to_str().unwrap()).await.is_err(), "refus si le dossier n'est pas vide");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(read(&da.join("src/main.c")).as_deref(), Some(&b"\0\0\0 corrompu"[..]), "le Mac n'est pas touché");
    assert!(!da.join("notes.txt").exists());
    assert_eq!(b.snapshot()["folders"][0]["paused"], false, "la synchro du PC continue");

    // Retour en arrière sur place, puis reprise de la synchro : là, la version repart vers le Mac.
    b.restore_snapshot(&fid, &good.id).await.unwrap();
    assert_eq!(read(&db.join("src/main.c")).as_deref(), Some(&b"int main() { return 0; }"[..]));
    assert_eq!(read(&db.join("notes.txt")).as_deref(), Some("à garder".as_bytes()));
    b.update_folder(&fid, None, Some(false), None).unwrap();

    wait_for("bonne version revenue sur le Mac", || {
        read(&da.join("src/main.c")).as_deref() == Some(&b"int main() { return 0; }"[..])
            && read(&da.join("notes.txt")).as_deref() == Some("à garder".as_bytes())
    })
    .await;
    assert!(conflict_copies(&da).is_empty() && conflict_copies(&db).is_empty(), "aucune copie de conflit attendue");
}

/// « Resynchroniser depuis zéro » : le PC (B) a perdu des fichiers sans que la synchro
/// le voie ; après la remise à zéro il les récupère, sans rien supprimer sur le Mac (A),
/// et un fichier recréé malgré une ancienne suppression n'est pas effacé.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reset_folder_resyncs_without_losing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (da, db) = (tmp.path().join("A"), tmp.path().join("B"));

    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("demande d'appairage sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    b.respond_pairing(&a.identity.id, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(&b.identity.id) && b.peers.lock().contains_key(&a.identity.id)).await;

    std::fs::create_dir_all(da.join("sub")).unwrap();
    std::fs::write(da.join("keep.txt"), "garde").unwrap();
    std::fs::write(da.join("sub/lost.txt"), "perdu sur B").unwrap();
    std::fs::write(da.join("old.txt"), "ancien").unwrap();
    let fid = a.add_folder("Projet", da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
    a.share_folder(&fid, &b.identity.id, ConflictPolicy::KeepBoth).unwrap();
    wait_for("invitation sur B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;
    b.accept_invitation(&a.identity.id, &fid, db.to_str().unwrap(), None).await.unwrap();
    wait_for("copie sur B", || read(&db.join("sub/lost.txt")).is_some() && read(&db.join("old.txt")).is_some()).await;

    // Une ancienne suppression, connue des deux côtés.
    std::fs::remove_file(da.join("old.txt")).unwrap();
    wait_for("suppression A → B", || !db.join("old.txt").exists()).await;

    // B dérive sans que la synchro le voie : un fichier disparaît, un autre est recréé.
    set_paused(&[&b], &fid, true).await;
    std::fs::remove_file(db.join("sub/lost.txt")).unwrap();
    std::fs::write(db.join("old.txt"), "recréé sur B").unwrap();

    b.reset_folder(&fid).await.unwrap();
    assert_eq!(b.snapshot()["folders"][0]["paused"], false);

    wait_for("B récupère le fichier perdu", || read(&db.join("sub/lost.txt")).as_deref() == Some("perdu sur B".as_bytes())).await;
    wait_for("le fichier recréé arrive sur A", || read(&da.join("old.txt")).as_deref() == Some("recréé sur B".as_bytes())).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(read(&da.join("sub/lost.txt")).as_deref(), Some("perdu sur B".as_bytes()), "rien n'est supprimé sur A");
    assert_eq!(read(&db.join("old.txt")).as_deref(), Some("recréé sur B".as_bytes()), "l'ancienne suppression ne l'emporte pas");
    assert_eq!(read(&db.join("keep.txt")).as_deref(), Some("garde".as_bytes()));
    assert!(conflict_copies(&da).is_empty() && conflict_copies(&db).is_empty(), "aucune copie de conflit attendue");
}

/// A prend la main sur B, parcourt ses dossiers et choisit elle-même où B enregistre le partage.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn remote_control_chooses_destination() {
    let tmp = tempfile::tempdir().unwrap();
    let a = node(&tmp.path().join("home-a")).await;
    let b = node(&tmp.path().join("home-b")).await;
    let (aid, bid) = (a.identity.id.clone(), b.identity.id.clone());

    a.pair_with(&format!("127.0.0.1:{}", b.sync_port())).await.unwrap();
    wait_for("demande d'appairage sur B", || b.snapshot()["pairings"].as_array().unwrap().len() == 1).await;
    b.respond_pairing(&aid, true).unwrap();
    wait_for("connexion", || a.peers.lock().contains_key(&bid) && b.peers.lock().contains_key(&aid)).await;

    let da = tmp.path().join("A");
    let parent = tmp.path().join("B-parent");
    std::fs::create_dir_all(parent.join("Existant")).unwrap();
    std::fs::create_dir_all(&da).unwrap();
    std::fs::write(da.join("doc.txt"), "à distance").unwrap();
    let fid = a.add_folder("Test", da.to_str().unwrap(), syncfiles::config::FolderMode::SendReceive).await.unwrap();
    a.share_folder(&fid, &bid, ConflictPolicy::KeepBoth).unwrap();
    wait_for("invitation sur B", || b.snapshot()["invitations"].as_array().unwrap().len() == 1).await;

    // Sans la main, rien n'est possible.
    assert!(a.remote_browse(&bid, "").await.is_err());
    assert!(a.remote_accept(&bid, &fid, "/tmp/x").await.is_err());

    // Demande refusée.
    a.request_control(&bid, None).unwrap();
    wait_for("demande de prise de main sur B", || b.snapshot()["devices"][0]["control_in"] == "pending").await;
    b.respond_control(&aid, false).unwrap();
    wait_for("refus reçu par A", || a.snapshot()["devices"][0]["control_out"] == "none").await;

    // Demande acceptée.
    a.request_control(&bid, None).unwrap();
    wait_for("demande de prise de main sur B", || b.snapshot()["devices"][0]["control_in"] == "pending").await;
    b.respond_control(&aid, true).unwrap();
    wait_for("A a la main", || a.snapshot()["devices"][0]["control_out"] == "granted").await;

    let listing = a.remote_browse(&bid, parent.to_str().unwrap()).await.unwrap();
    assert_eq!(listing["dirs"][0]["name"], "Existant");

    let dest = parent.join("Reçu");
    a.remote_accept(&bid, &fid, dest.to_str().unwrap()).await.unwrap();
    assert!(b.snapshot()["invitations"].as_array().unwrap().is_empty());
    wait_for("fichier reçu sur B à l'emplacement choisi par A", || read(&dest.join("doc.txt")).as_deref() == Some("à distance".as_bytes())).await;

    // Pause et reprise à distance.
    a.remote_set_paused(&bid, &fid, true).await.unwrap();
    assert_eq!(b.snapshot()["folders"][0]["paused"], true);
    a.remote_set_paused(&bid, &fid, false).await.unwrap();
    assert_eq!(b.snapshot()["folders"][0]["paused"], false);

    // B reprend la main : A ne peut plus parcourir ni mettre en pause.
    b.end_control(&aid);
    wait_for("fin de prise de main sur A", || a.snapshot()["devices"][0]["control_out"] == "none").await;
    assert!(a.remote_browse(&bid, "").await.is_err());
    assert!(a.remote_set_paused(&bid, &fid, true).await.is_err());

    // Code d'accès : un mauvais code est refusé, le bon accorde la main sans confirmation, une seule fois.
    let (code, _) = b.new_control_code();
    a.request_control(&bid, Some("000-000".into())).unwrap();
    wait_for("mauvais code refusé", || a.snapshot()["devices"][0]["control_out"] == "none").await;
    a.request_control(&bid, Some(code.clone())).unwrap();
    wait_for("main accordée par code", || a.snapshot()["devices"][0]["control_out"] == "granted").await;
    assert_eq!(b.snapshot()["devices"][0]["control_in"], "granted");
    a.end_control(&bid);
    wait_for("fin côté B", || b.snapshot()["devices"][0]["control_in"] == "none").await;
    a.request_control(&bid, Some(code)).unwrap();
    wait_for("code déjà utilisé refusé", || a.snapshot()["devices"][0]["control_out"] == "none").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(a.snapshot()["devices"][0]["control_out"], "none");
    assert_eq!(b.snapshot()["devices"][0]["control_in"], "none");
}
