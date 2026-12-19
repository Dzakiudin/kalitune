//! Alamat LAN dan kode QR.

use std::net::{IpAddr, Ipv4Addr};

use qrcode::QrCode;
use qrcode::render::{svg, unicode};

/// Benar untuk 10/8, 172.16/12, dan 192.168/16.
pub fn is_private(ip: Ipv4Addr) -> bool {
    ip.is_private()
}

fn rank(ip: Ipv4Addr) -> u8 {
    match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        _ => 2,
    }
}

/// `http://<ipv4>:<port>` untuk setiap IPv4 privat; 192.168 dulu, lalu 10, lalu 172.
pub fn lan_urls(port: u16) -> Vec<String> {
    let mut ips: Vec<Ipv4Addr> = local_ip_address::list_afinet_netifas()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, ip)| match ip {
            IpAddr::V4(v4) if is_private(v4) => Some(v4),
            _ => None,
        })
        .collect();
    ips.sort_by_key(|ip| (rank(*ip), *ip));
    ips.dedup();
    ips.into_iter().map(|ip| format!("http://{ip}:{port}")).collect()
}

pub fn qr_svg(text: &str) -> String {
    match QrCode::new(text.as_bytes()) {
        Ok(code) => {
            let full = code
                .render::<svg::Color>()
                .min_dimensions(200, 200)
                .quiet_zone(true)
                .build();
            // buang deklarasi XML/DOCTYPE supaya bisa disisipkan langsung ke HTML
            match full.find("<svg") {
                Some(i) => full[i..].to_string(),
                None => full,
            }
        }
        Err(_) => String::from("<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
    }
}

pub fn qr_terminal(text: &str) -> String {
    match QrCode::new(text.as_bytes()) {
        Ok(code) => code
            .render::<unicode::Dense1x2>()
            .quiet_zone(true)
            .build(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ranges() {
        assert!(is_private("192.168.1.5".parse().unwrap()));
        assert!(is_private("10.0.0.2".parse().unwrap()));
        assert!(is_private("172.20.1.1".parse().unwrap()));
    }

    #[test]
    fn public_and_loopback_rejected() {
        assert!(!is_private("8.8.8.8".parse().unwrap()));
        assert!(!is_private("127.0.0.1".parse().unwrap()));
        assert!(!is_private("172.32.0.1".parse().unwrap()));
    }

    #[test]
    fn qr_outputs() {
        assert!(qr_svg("http://192.168.1.5:8080").starts_with("<svg"));
        assert!(!qr_terminal("http://192.168.1.5:8080").is_empty());
    }
}
