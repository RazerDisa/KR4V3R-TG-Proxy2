//! Разбор IP-пакетов ровно в том объёме, который нужен для выбора пути.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use masquevpn::smart_dns::wire::{
    ipv4_header_checksum, transport_checksum_v4, transport_checksum_v6,
};

pub const TCP: u8 = 6;
pub const UDP: u8 = 17;
pub const FIN: u8 = 1;
pub const SYN: u8 = 2;
pub const RST: u8 = 4;
pub const ACK: u8 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Flow {
    pub proto: u8,
    pub src: SocketAddr,
    pub dst: SocketAddr,
}

#[derive(Debug, Clone, Copy)]
pub struct Parsed<'a> {
    pub flow: Flow,
    /// Сегмент TCP или датаграмма UDP вместе с заголовком.
    pub segment: &'a [u8],
}

impl Parsed<'_> {
    pub fn tcp_flags(&self) -> u8 {
        self.segment[13]
    }

    pub fn udp_payload(&self) -> &[u8] {
        &self.segment[8..]
    }
}

pub fn dst_ip(packet: &[u8]) -> Option<IpAddr> {
    match packet.first()? >> 4 {
        4 if packet.len() >= 20 => Some(Ipv4Addr::from(<[u8; 4]>::try_from(&packet[16..20]).ok()?).into()),
        6 if packet.len() >= 40 => Some(Ipv6Addr::from(<[u8; 16]>::try_from(&packet[24..40]).ok()?).into()),
        _ => None,
    }
}

/// TCP или UDP целиком. Фрагменты и прочие протоколы дают `None`.
pub fn parse(packet: &[u8]) -> Option<Parsed<'_>> {
    let (proto, src, dst, segment): (u8, IpAddr, IpAddr, &[u8]) = match packet.first()? >> 4 {
        4 => {
            let header = usize::from(packet[0] & 15) * 4;
            let total = usize::from(u16::from_be_bytes([*packet.get(2)?, *packet.get(3)?]));
            if header < 20 || total < header || total > packet.len() {
                return None;
            }
            if u16::from_be_bytes([packet[6], packet[7]]) & 0x3fff != 0 {
                return None;
            }
            let src = Ipv4Addr::from(<[u8; 4]>::try_from(&packet[12..16]).ok()?);
            let dst = Ipv4Addr::from(<[u8; 4]>::try_from(&packet[16..20]).ok()?);
            (packet[9], src.into(), dst.into(), &packet[header..total])
        }
        6 => {
            let total = 40 + usize::from(u16::from_be_bytes([*packet.get(4)?, *packet.get(5)?]));
            if total > packet.len() {
                return None;
            }
            let src = Ipv6Addr::from(<[u8; 16]>::try_from(&packet[8..24]).ok()?);
            let dst = Ipv6Addr::from(<[u8; 16]>::try_from(&packet[24..40]).ok()?);
            (packet[6], src.into(), dst.into(), &packet[40..total])
        }
        _ => return None,
    };
    let min = match proto {
        TCP => 20,
        UDP => 8,
        _ => return None,
    };
    if segment.len() < min {
        return None;
    }
    let port = |at: usize| u16::from_be_bytes([segment[at], segment[at + 1]]);
    Some(Parsed {
        flow: Flow { proto, src: SocketAddr::new(src, port(0)), dst: SocketAddr::new(dst, port(2)) },
        segment,
    })
}

/// Ответ «соединение отклонено» на сегмент `to`. На чужой RST не отвечаем.
pub fn tcp_reset(to: &Parsed<'_>) -> Option<Vec<u8>> {
    let seg = to.segment;
    let flags = seg[13];
    if flags & RST != 0 {
        return None;
    }
    let word = |at: usize| u32::from_be_bytes([seg[at], seg[at + 1], seg[at + 2], seg[at + 3]]);
    let data = seg.len().saturating_sub(usize::from(seg[12] >> 4) * 4) as u32;
    let (seq, ack, out_flags) = if flags & ACK != 0 {
        (word(8), 0, RST)
    } else {
        let len = data + u32::from(flags & SYN != 0) + u32::from(flags & FIN != 0);
        (0, word(4).wrapping_add(len), RST | ACK)
    };
    let mut tcp = [0u8; 20];
    tcp[0..2].copy_from_slice(&to.flow.dst.port().to_be_bytes());
    tcp[2..4].copy_from_slice(&to.flow.src.port().to_be_bytes());
    tcp[4..8].copy_from_slice(&seq.to_be_bytes());
    tcp[8..12].copy_from_slice(&ack.to_be_bytes());
    tcp[12] = 5 << 4;
    tcp[13] = out_flags;
    match (to.flow.dst.ip(), to.flow.src.ip()) {
        (IpAddr::V4(from), IpAddr::V4(dest)) => {
            let sum = transport_checksum_v4(from, dest, TCP, &tcp);
            tcp[16..18].copy_from_slice(&sum.to_be_bytes());
            let mut ip = [0u8; 20];
            ip[0] = 0x45;
            ip[2..4].copy_from_slice(&40u16.to_be_bytes());
            ip[6] = 0x40;
            ip[8] = 64;
            ip[9] = TCP;
            ip[12..16].copy_from_slice(&from.octets());
            ip[16..20].copy_from_slice(&dest.octets());
            let sum = ipv4_header_checksum(&ip);
            ip[10..12].copy_from_slice(&sum.to_be_bytes());
            Some([&ip[..], &tcp[..]].concat())
        }
        (IpAddr::V6(from), IpAddr::V6(dest)) => {
            let sum = transport_checksum_v6(from, dest, TCP, &tcp);
            tcp[16..18].copy_from_slice(&sum.to_be_bytes());
            let mut ip = [0u8; 40];
            ip[0] = 0x60;
            ip[4..6].copy_from_slice(&20u16.to_be_bytes());
            ip[6] = TCP;
            ip[7] = 64;
            ip[8..24].copy_from_slice(&from.octets());
            ip[24..40].copy_from_slice(&dest.octets());
            Some([&ip[..], &tcp[..]].concat())
        }
        _ => None,
    }
}
