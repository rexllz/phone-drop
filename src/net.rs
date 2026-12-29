//! Find the address the phone can reach, and make the QR code for it.
use crate::{
    Res,
    cards::{Card, cards},
};
use qrcode::{Color, EcLevel, QrCode};
use std::{
    net::{IpAddr, Ipv4Addr},
    ops::RangeInclusive,
};
use tiny_http::Server;

/// Fixed because the firewall has to know them: keep equal to the README. Several, so that more
/// than one transfer can wait, and below the range the kernel uses for outgoing connections.
const PORTS: RangeInclusive<u16> = 28780..=28787;

pub const UNREACHED: &str = "No phone opened the page. Check that the phone is on the same network, that the \
network lets devices talk to each other (guest networks often do not), and that the firewall lets phone-drop accept \
connections on TCP 28780 to 28787.";

/// No 0/O or 1/I, so the address can also be typed.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

struct Link {
    ip: Ipv4Addr,
    mask: u32,
    card: Card,
}

/// Listen only on the address in the QR code, not on every network.
pub fn listen() -> Res<(Server, String)> {
    let ip = pick(&links()?).ok_or("this computer is not connected to a local network")?;
    let mut last = None;
    for port in PORTS {
        match Server::http((ip, port)) {
            Ok(server) => return Ok((server, format!("{ip}:{port}"))),
            Err(e) => last = Some(e),
        }
    }
    Err(format!("cannot listen on {ip}: {}", last.unwrap()).into())
}

/// 40 random bits: only someone who sees the code can use the page.
pub fn token() -> Res<String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| LETTERS[usize::from(b % 32)] as char).collect())
}

fn links() -> Res<Vec<Link>> {
    let card = cards()?;
    Ok(if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|i| {
            let if_addrs::IfAddr::V4(v4) = i.addr else { return None };
            let card = card(&i.name).filter(|_| !v4.ip.is_link_local())?;
            Some(Link {
                ip: v4.ip,
                mask: v4.netmask.into(),
                card,
            })
        })
        .collect())
}

/// The main connection, unless Wi-Fi is a different network: phones are on Wi-Fi.
fn pick(links: &[Link]) -> Option<IpAddr> {
    let rank = |l: &&Link| (l.card.rank.is_none(), l.card.rank);
    let net = |l: &Link| (u32::from(l.ip) & l.mask, l.mask);
    let main = links.iter().min_by_key(rank)?;
    let wifi = links.iter().filter(|l| l.card.wireless).min_by_key(rank);
    Some(wifi.filter(|w| net(w) != net(main)).unwrap_or(main).ip.into())
}

/// Two rows per line of text. Blocks are the light parts, and the border keeps every line free of
/// spaces at its ends, so nothing is lost when an agent repeats it in a chat.
pub fn qr(content: &str) -> Res<String> {
    const BORDER: usize = 2;
    let code = QrCode::with_error_correction_level(content, EcLevel::M).map_err(|e| e.to_string())?;
    let (width, colors) = (code.width(), code.to_colors());
    let light = |x: usize, y: usize| {
        let inside = (BORDER..width + BORDER).contains(&x) && (BORDER..width + BORDER).contains(&y);
        !inside || colors[(y - BORDER) * width + x - BORDER] == Color::Light
    };
    let size = width + 2 * BORDER;
    let mut text = String::new();
    for y in (0..size).step_by(2) {
        for x in 0..size {
            text.push(match (light(x, y), light(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        text.push('\n');
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(ip: [u8; 4], wireless: bool, rank: Option<u32>) -> Link {
        Link {
            ip: ip.into(),
            mask: 0xffff_ff00,
            card: Card { wireless, rank },
        }
    }

    #[test]
    fn picks_the_network_the_phone_is_on() {
        let cable = || link([192, 168, 1, 5], false, Some(100));
        let same = link([192, 168, 1, 6], true, Some(600));
        let other = link([10, 0, 0, 6], true, Some(600));
        let hotspot = link([10, 42, 0, 1], true, None);
        assert_eq!(pick(&[same, cable()]), Some([192, 168, 1, 5].into()));
        assert_eq!(pick(&[cable(), other]), Some([10, 0, 0, 6].into()));
        assert_eq!(pick(&[cable(), hotspot]), Some([10, 42, 0, 1].into()));
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn longest_address_still_gives_a_small_code() {
        let code = qr("HTTP://255.255.255.255:28787/ABCDEFGH").unwrap();
        let lines: Vec<_> = code.lines().collect();
        assert_eq!(lines.len(), 15);
        assert!(
            lines
                .iter()
                .all(|l| l.chars().count() == 29 && !l.starts_with(' ') && !l.ends_with(' '))
        );
    }

    #[test]
    fn documented_ports_are_the_real_ones() {
        let (first, last) = (PORTS.start(), PORTS.end());
        let readme = include_str!("../README.md");
        assert!(readme.contains(&format!("{first}:{last}/tcp")) && readme.contains(&format!("{first}-{last}/tcp")));
        for text in [readme, UNREACHED, include_str!("setup.rs")] {
            assert!(text.contains(&format!("{first} to {last}")));
        }
    }
}
