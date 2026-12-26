//! The addresses of the local network, and the firewall that can close them.

use std::net::{IpAddr, Ipv4Addr};
#[cfg(target_os = "linux")]
use std::path::Path;

use if_addrs::{IfAddr, IfOperStatus, get_if_addrs};

/// Which devices this one talks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    /// The devices of the local network.
    Local,
    /// Only this computer, at one of its own addresses and without a search for others. The tests
    /// use it.
    Loopback(Ipv4Addr),
}

/// The private addresses that a person has at home, the most usual first. The last ones are of a
/// cable between two devices and of private networks over the internet.
const LOCAL: [(Ipv4Addr, u32); 5] = [
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
];

/// An address of this device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnAddress {
    pub(crate) ip: Ipv4Addr,
    /// How many bits of the address belong to the network.
    prefix: u8,
}

impl Network {
    /// Whether this device can talk to an address. A code can hold any address, so without this it
    /// could send the device to any computer on the internet.
    pub(crate) fn allows(self, address: IpAddr) -> bool {
        let IpAddr::V4(address) = address.to_canonical() else {
            return false;
        };
        match self {
            Self::Local => rank(address).is_some(),
            Self::Loopback(_) => address.is_loopback(),
        }
    }

    /// The address where this device listens.
    pub(crate) fn listens_at(self) -> Ipv4Addr {
        match self {
            Self::Local => Ipv4Addr::UNSPECIFIED,
            Self::Loopback(address) => address,
        }
    }

    /// The addresses of this device where another one can find it, the most likely first.
    pub(crate) fn own_addresses(self) -> std::io::Result<Vec<OwnAddress>> {
        let mut found: Vec<OwnAddress> = get_if_addrs()?
            .into_iter()
            .filter(|interface| interface.oper_status != IfOperStatus::Down)
            .filter_map(|interface| match interface.addr {
                IfAddr::V4(address) if self.allows(address.ip.into()) => Some(OwnAddress {
                    ip: address.ip,
                    prefix: address.prefixlen,
                }),
                _ => None,
            })
            .collect();
        found.sort_by_key(|address| rank(address.ip));
        Ok(found)
    }
}

/// The place of an address in [`LOCAL`]. Nothing when it is not local.
fn rank(address: Ipv4Addr) -> Option<usize> {
    LOCAL.iter().position(|&(network, prefix)| {
        address.to_bits() >> (32 - prefix) == network.to_bits() >> (32 - prefix)
    })
}

/// The command that lets the other devices through the firewall of this system. Nothing when no
/// firewall is on that needs one. Windows asks the person by itself. The app never runs it,
/// because it needs the rights of an administrator.
#[cfg(target_os = "linux")]
pub(crate) fn firewall_command(port: u16, addresses: &[OwnAddress]) -> Option<String> {
    if Path::new("/run/firewalld").exists() {
        return Some(format!(
            "sudo firewall-cmd --permanent --add-port={port}/tcp && sudo firewall-cmd --reload"
        ));
    }
    let settings = std::fs::read_to_string("/etc/ufw/ufw.conf").ok()?;
    ufw_command(&settings, port, addresses)
}

/// Other systems have no firewall that needs a command.
#[cfg(not(target_os = "linux"))]
pub(crate) fn firewall_command(_port: u16, _addresses: &[OwnAddress]) -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
fn ufw_command(settings: &str, port: u16, addresses: &[OwnAddress]) -> Option<String> {
    let is_on = settings
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("enabled=yes"));
    let address = addresses.first().filter(|_| is_on)?;
    let mask = u32::MAX
        .checked_shl(32 - u32::from(address.prefix))
        .unwrap_or(0);
    let network = Ipv4Addr::from_bits(address.ip.to_bits() & mask);
    let prefix = address.prefix;
    Some(format!(
        "sudo ufw allow from {network}/{prefix} to any port {port} proto tcp"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_addresses_are_allowed() {
        let allows = |network: Network, text: &str| {
            text.parse()
                .is_ok_and(|address: IpAddr| network.allows(address))
        };
        for text in [
            "192.168.1.5",
            "10.1.2.3",
            "172.31.0.1",
            "169.254.3.4",
            "100.100.1.1",
            "::ffff:192.168.1.5",
        ] {
            assert!(allows(Network::Local, text), "{text}");
        }
        for text in [
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "127.0.0.1",
            "0.0.0.0",
            "224.0.0.251",
            "255.255.255.255",
            "2001:db8::1",
        ] {
            assert!(!allows(Network::Local, text), "{text}");
        }
        let loopback = Network::Loopback(Ipv4Addr::LOCALHOST);
        assert!(allows(loopback, "127.0.0.1"));
        assert!(!allows(loopback, "192.168.1.5"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_command_opens_the_firewall_only_for_the_network() {
        let address = OwnAddress {
            ip: Ipv4Addr::new(192, 168, 1, 77),
            prefix: 24,
        };
        assert_eq!(
            ufw_command("ENABLED=yes\nLOGLEVEL=low", 4000, &[address]).as_deref(),
            Some("sudo ufw allow from 192.168.1.0/24 to any port 4000 proto tcp")
        );
        assert_eq!(ufw_command("ENABLED=no", 4000, &[address]), None);
        assert_eq!(ufw_command("ENABLED=yes", 4000, &[]), None);
    }
}
