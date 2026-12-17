//! Annonce mDNS du serveur (`_ledpanel._tcp`, docs/conception.md §4.1) : les
//! objets trouvent le serveur sans IP codée en dur.

use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::Ipv4Addr;
use tracing::{info, warn};

pub const SERVICE_TYPE: &str = "_ledpanel._tcp.local.";

/// Adaptateurs virtuels à ignorer : leurs adresses ne sont pas joignables
/// depuis le Wi-Fi (Docker, Hyper-V, WSL, VPN…).
const VIRTUAL_HINTS: [&str; 8] = ["vethernet", "docker", "wsl", "virtualbox", "vmware", "hyper-v", "tailscale", "loopback"];

/// Meilleure adresse IPv4 du réseau local : `LED_ADVERTISE_IP` si défini,
/// sinon une adresse privée d'un adaptateur physique (192.168.x en priorité).
pub fn lan_address() -> Option<Ipv4Addr> {
    if let Ok(value) = std::env::var("LED_ADVERTISE_IP") {
        match value.parse() {
            Ok(ip) => return Some(ip),
            Err(_) => warn!(%value, "LED_ADVERTISE_IP invalide, ignorée"),
        }
    }
    let interfaces = if_addrs::get_if_addrs().ok()?;
    interfaces
        .iter()
        .filter(|i| !i.is_loopback())
        .filter(|i| {
            let name = i.name.to_lowercase();
            !VIRTUAL_HINTS.iter().any(|hint| name.contains(hint))
        })
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        })
        .min_by_key(|ip| match ip.octets() {
            [192, 168, ..] => 0,
            [10, ..] => 1,
            _ => 2,
        })
}

/// Publie le service. Le démon doit rester en vie tant que le serveur tourne.
pub fn advertise(port: u16) -> Option<ServiceDaemon> {
    let Some(ip) = lan_address() else {
        warn!("Aucune adresse IPv4 locale trouvée : annonce mDNS désactivée");
        return None;
    };
    let daemon = match ServiceDaemon::new() {
        Ok(daemon) => daemon,
        Err(e) => {
            warn!(error = %e, "Démarrage mDNS impossible");
            return None;
        }
    };
    let host = format!("esp-led-manager-{}.local.", ip.to_string().replace('.', "-"));
    let properties = [("path", "/ws/device")];
    let info = match ServiceInfo::new(SERVICE_TYPE, "esp-led-manager", &host, ip.to_string().as_str(), port, &properties[..]) {
        Ok(info) => info,
        Err(e) => {
            warn!(error = %e, "Service mDNS invalide");
            return None;
        }
    };
    match daemon.register(info) {
        Ok(()) => {
            info!(%ip, port, "Serveur annoncé en mDNS ({SERVICE_TYPE})");
            Some(daemon)
        }
        Err(e) => {
            warn!(error = %e, "Annonce mDNS impossible");
            None
        }
    }
}
