//! What the system knows about its network cards. A VPN or a container bridge is not one: no phone is there.

#[derive(Debug, PartialEq)]
pub struct Card {
    pub wireless: bool,
    /// The system prefers the lowest. None if the card does not lead to the internet.
    pub rank: Option<u32>,
}

#[cfg(target_os = "linux")]
pub use linux::cards;
#[cfg(target_os = "macos")]
pub use macos::cards;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("phone-drop does not know how to find the network cards of this system");

#[cfg(target_os = "linux")]
mod linux {
    use super::Card;
    use std::{fs, io, path::Path};

    /// Look up a card by the name of its interface.
    pub fn cards() -> io::Result<impl Fn(&str) -> Option<Card>> {
        let routes = fs::read_to_string("/proc/net/route")?;
        Ok(move |name: &str| {
            let sys = Path::new("/sys/class/net").join(name);
            sys.join("device").exists().then(|| Card {
                wireless: sys.join("wireless").exists(),
                rank: metric(&routes, name),
            })
        })
    }

    /// The metric of the default route.
    fn metric(routes: &str, name: &str) -> Option<u32> {
        routes
            .lines()
            .skip(1)
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .filter(|f| f.len() > 7 && f[0] == name && f[1] == "00000000" && f[7] == "00000000")
            .filter_map(|f| f[6].parse().ok())
            .min()
    }

    #[test]
    fn reads_the_default_route() {
        let routes = "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU Window IRTT\n\
            lan0 00000000 0101A8C0 0003 0 0 100 00000000 0 0 0\n\
            lan1 0001A8C0 00000000 0001 0 0 600 00FFFFFF 0 0 0\n";
        assert_eq!(metric(routes, "lan0"), Some(100));
        assert_eq!(metric(routes, "lan1"), None);
    }
}

/// Also built for tests elsewhere, because reading the list needs no Mac.
#[cfg(any(target_os = "macos", test))]
mod macos {
    use super::Card;

    /// Look up a card by the name of its interface.
    #[cfg(target_os = "macos")]
    pub fn cards() -> std::io::Result<impl Fn(&str) -> Option<Card>> {
        let out = std::process::Command::new("/usr/sbin/networksetup")
            .arg("-listnetworkserviceorder")
            .output()?;
        if !out.status.success() {
            return Err(std::io::Error::other("cannot read the network services"));
        }
        let services = String::from_utf8_lossy(&out.stdout).into_owned();
        Ok(move |name: &str| card(&services, name))
    }

    /// The services are in the order the system prefers them. A VPN has no device.
    fn card(services: &str, name: &str) -> Option<Card> {
        services
            .lines()
            .filter_map(|l| {
                l.trim()
                    .strip_prefix("(Hardware Port: ")?
                    .strip_suffix(')')?
                    .rsplit_once(", Device: ")
            })
            .zip(0..)
            .find(|((_, device), _)| !name.is_empty() && *device == name)
            .map(|((port, _), rank)| Card {
                // Macs before 2011 say AirPort.
                wireless: matches!(port, "Wi-Fi" | "AirPort"),
                rank: Some(rank),
            })
    }

    #[test]
    fn reads_the_service_order() {
        let services = "An asterisk (*) denotes that a network service is disabled.\n\
            (1) Work VPN\n(Hardware Port: IPSec, Device: )\n\n\
            (2) USB, 10/100 LAN\n(Hardware Port: USB, 10/100 LAN, Device: en7)\n\n\
            (*) Thunderbolt Bridge\n(Hardware Port: Thunderbolt Bridge, Device: bridge0)\n\n\
            (3) Wi-Fi\n(Hardware Port: Wi-Fi, Device: en0)\n";
        let (lan, wifi) = (card(services, "en7").unwrap(), card(services, "en0").unwrap());
        assert!(!lan.wireless && wifi.wireless && lan.rank < wifi.rank);
        for other in ["utun3", "lo0", "en", ""] {
            assert_eq!(card(services, other), None);
        }
    }
}
