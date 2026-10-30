//! Découverte automatique des machines du réseau local via mDNS.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use mdns_sd::{DaemonEvent, ServiceDaemon, ServiceEvent, ServiceInfo};
use tracing::debug;

use crate::app::{App, Discovered};

const SERVICE: &str = "_syncfiles._tcp.local.";

/// (Ré)annonce cette machine sur le réseau, par exemple après un changement de nom.
pub fn announce(app: &App, mdns: &ServiceDaemon) -> Result<()> {
    let instance: String = app.identity.id.replace('-', "").chars().take(12).collect();
    // Nom d'hôte propre à SyncFiles : réutiliser celui de la machine entrerait en conflit
    // avec le système, qui renommerait alors l'ordinateur (« MonMac-2.local »).
    let host = format!("syncfiles-{}.local.", instance.to_lowercase());
    let name = app.name();
    let props = [("id", app.identity.id.as_str()), ("name", name.as_str())];
    let info = ServiceInfo::new(SERVICE, &instance, &host, "", app.sync_port(), &props[..])?
        .enable_addr_auto();
    mdns.register(info)?;
    Ok(())
}

/// Intervalle de relance de la recherche : sans elle, mdns-sd espace ses requêtes jusqu'à
/// une heure, et une machine dont l'annonce a expiré (veille, Wi-Fi coupé) reste invisible.
const REFRESH: Duration = Duration::from_secs(60);
/// Ré-annonce de sécurité, en plus de celle faite à chaque nouvelle adresse IP.
const REANNOUNCE: Duration = Duration::from_secs(5 * 60);

pub fn start(app: Arc<App>) -> Result<()> {
    let mdns = ServiceDaemon::new()?;
    announce(&app, &mdns)?;
    let monitor = mdns.monitor()?;
    *app.mdns.lock() = Some(mdns.clone());

    // mdns-sd n'annonce pas de lui-même sur une adresse apparue après le démarrage
    // (réveil, changement de Wi-Fi) : on s'en charge, sinon les autres ne nous voient plus.
    let a = app.clone();
    let m = mdns.clone();
    tokio::spawn(async move {
        let mut last = Instant::now();
        loop {
            let ip_added = tokio::time::timeout(REANNOUNCE, monitor.recv_async()).await;
            match ip_added {
                Ok(Ok(DaemonEvent::IpAdd(ip))) => {
                    debug!("nouvelle adresse {ip} : ré-annonce");
                    // Réseau retrouvé : on redemande aussi tout de suite qui est là.
                    a.rediscover.notify_one();
                }
                Ok(Ok(_)) if last.elapsed() < REANNOUNCE => continue,
                Ok(Ok(_)) | Err(_) => {}
                Ok(Err(_)) => return,
            }
            last = Instant::now();
            if let Err(e) = announce(&a, &m) {
                debug!("ré-annonce : {e}");
            }
        }
    });

    tokio::spawn(async move {
        loop {
            let Ok(events) = mdns.browse(SERVICE) else { return };
            let until = tokio::time::sleep(REFRESH);
            tokio::pin!(until);
            loop {
                let event = tokio::select! {
                    e = events.recv_async() => match e { Ok(e) => e, Err(_) => break },
                    _ = &mut until => break,
                    _ = app.rediscover.notified() => break,
                };
                handle(&app, event);
            }
            let _ = mdns.stop_browse(SERVICE);
            // Les événements restés en attente (dont SearchStopped) sont ignorés.
            while events.try_recv().is_ok() {}
        }
    });
    Ok(())
}

fn handle(app: &App, event: ServiceEvent) {
    match event {
        ServiceEvent::ServiceResolved(info) => {
            let Some(id) = info.get_property_val_str("id").map(str::to_string) else { return };
            if id == app.identity.id {
                return;
            }
            let name = info.get_property_val_str("name").unwrap_or("Machine").to_string();
            let mut ips: Vec<IpAddr> = info.get_addresses().iter().copied().collect();
            ips.sort_by_key(|ip| (!ip.is_ipv4(), *ip));
            let addrs: Vec<SocketAddr> = ips.into_iter().map(|ip| SocketAddr::new(ip, info.get_port())).collect();
            debug!("découverte : {name} {addrs:?}");
            let fresh = Discovered { name, addrs, fullname: info.get_fullname().to_string() };
            let changed = app.discovered.lock().insert(id, fresh.clone()).is_none_or(|old| old != fresh);
            if changed {
                app.dial_now.notify_one();
                app.emit();
            }
        }
        ServiceEvent::ServiceRemoved(_, fullname) => {
            app.discovered.lock().retain(|_, d| d.fullname != fullname);
            app.emit();
        }
        _ => {}
    }
}
