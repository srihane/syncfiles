//! Découverte automatique des machines du réseau local via mDNS.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use anyhow::Result;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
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

pub fn start(app: Arc<App>) -> Result<()> {
    let mdns = ServiceDaemon::new()?;
    announce(&app, &mdns)?;
    let events = mdns.browse(SERVICE)?;
    *app.mdns.lock() = Some(mdns);

    tokio::spawn(async move {
        while let Ok(event) = events.recv_async().await {
            match event {
                ServiceEvent::ServiceResolved(info) => {
                    let Some(id) = info.get_property_val_str("id").map(str::to_string) else { continue };
                    if id == app.identity.id {
                        continue;
                    }
                    let name = info.get_property_val_str("name").unwrap_or("Machine").to_string();
                    let mut ips: Vec<IpAddr> = info.get_addresses().iter().copied().collect();
                    ips.sort_by_key(|ip| (!ip.is_ipv4(), *ip));
                    let addrs: Vec<SocketAddr> = ips.into_iter().map(|ip| SocketAddr::new(ip, info.get_port())).collect();
                    debug!("découverte : {name} {addrs:?}");
                    app.discovered.lock().insert(id, Discovered { name, addrs, fullname: info.get_fullname().to_string() });
                    app.dial_now.notify_one();
                    app.emit();
                }
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    app.discovered.lock().retain(|_, d| d.fullname != fullname);
                    app.emit();
                }
                _ => {}
            }
        }
    });
    Ok(())
}
