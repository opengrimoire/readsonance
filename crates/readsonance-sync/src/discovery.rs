//! How devices find each other on the local network: each one says that it is there, with a random
//! name that is new after each start. Only the certificate tells which device it is.

use std::collections::BTreeMap;
use std::net::SocketAddr;

use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::watch;

use crate::network::Network;

/// The type of the service.
const SERVICE: &str = "_readsonance._tcp.local.";
/// The most devices that this one remembers. Anybody on the network can invent them.
const MOST_FOUND: usize = 64;
/// The most addresses of one device. A computer with virtual networks has several.
const MOST_ADDRESSES: usize = 16;

/// The devices that say that they are there, by their random name.
pub(crate) type Found = BTreeMap<String, Vec<SocketAddr>>;

/// The search and the sign of this device. Both end when this is dropped.
pub(crate) struct Discovery {
    daemon: ServiceDaemon,
    found: watch::Receiver<Found>,
}

impl Discovery {
    pub(crate) fn start(port: u16) -> Result<Self, mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        let (tell, found) = watch::channel(Found::new());
        let discovery = Self { daemon, found };
        discovery
            .daemon
            .disable_interface(vec![IfKind::IPv6, IfKind::LoopbackV4])?;
        let mut random = [0; 8];
        getrandom::fill(&mut random).map_err(|error| mdns_sd::Error::Msg(error.to_string()))?;
        let name = format!("{:016x}", u64::from_be_bytes(random));
        let host = format!("{name}.local.");
        let properties: &[(&str, &str)] = &[];
        let sign =
            ServiceInfo::new(SERVICE, &name, &host, "", port, properties)?.enable_addr_auto();
        let own = sign.get_fullname().to_owned();
        discovery.daemon.register(sign)?;
        let events = discovery.daemon.browse(SERVICE)?;
        tokio::spawn(async move {
            // The channel closes when the daemon stops.
            while let Ok(event) = events.recv_async().await {
                follow(event, &own, &tell);
            }
        });
        Ok(discovery)
    }

    pub(crate) fn found(&self) -> watch::Receiver<Found> {
        self.found.clone()
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // It fails only when the daemon stopped already.
        let _ = self.daemon.shutdown();
    }
}

fn follow(event: ServiceEvent, own: &str, tell: &watch::Sender<Found>) {
    match event {
        ServiceEvent::ServiceResolved(service) if service.get_fullname() != own => {
            let mut addresses: Vec<SocketAddr> = service
                .get_addresses()
                .iter()
                .map(mdns_sd::ScopedIp::to_ip_addr)
                .filter(|address| Network::Local.allows(*address))
                .map(|address| SocketAddr::new(address, service.get_port()))
                .collect();
            addresses.sort_unstable();
            addresses.truncate(MOST_ADDRESSES);
            let name = service.get_fullname().to_owned();
            tell.send_if_modified(|found| {
                let has_room = found.len() < MOST_FOUND || found.contains_key(&name);
                has_room && found.insert(name, addresses.clone()) != Some(addresses)
            });
        }
        ServiceEvent::ServiceRemoved(_, name) => {
            tell.send_if_modified(|found| found.remove(&name).is_some());
        }
        _ => {}
    }
}
