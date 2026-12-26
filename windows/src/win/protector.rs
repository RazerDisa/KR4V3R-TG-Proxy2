//! Сокеты самого движка и исключённых программ: всегда через настоящую сеть.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::os::windows::io::AsRawSocket;
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use masquevpn::smart_dns::wire::{build_a_query, extract_ipv4_answers};
use usque_transport::{DirectEgressLease, DirectProtocol, SocketHandle, SocketProtector};
use windows::Win32::Networking::WinSock::*;

use super::net::Physical;
use crate::engine::bypass::Egress;

pub struct Protector {
    physical: RwLock<Physical>,
    generation: AtomicU64,
}

fn bind(socket: SOCKET, index: u32, ipv6: bool) -> io::Result<()> {
    let (level, option, value) = if ipv6 {
        (IPPROTO_IPV6.0, IPV6_UNICAST_IF, index)
    } else {
        // Для IPv4 номер адаптера передаётся в сетевом порядке байтов.
        (IPPROTO_IP.0, IP_UNICAST_IF, index.to_be())
    };
    match unsafe { setsockopt(socket, level, option, Some(&value.to_ne_bytes())) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

impl Protector {
    pub fn new(physical: Physical) -> Self {
        Self { physical: RwLock::new(physical), generation: AtomicU64::new(1) }
    }

    /// Новое поколение сети заставляет движок перенести соединение.
    pub fn update(&self, new: Physical) -> bool {
        let mut current = self.physical.write().unwrap();
        if *current == new {
            return false;
        }
        *current = new;
        self.generation.fetch_add(1, Ordering::AcqRel);
        true
    }

    pub fn online(&self) -> bool {
        self.physical.read().unwrap().online()
    }

    fn index(&self, ipv6: bool) -> io::Result<u32> {
        let p = self.physical.read().unwrap();
        if ipv6 { p.v6 } else { p.v4 }.ok_or_else(|| io::ErrorKind::NetworkUnreachable.into())
    }

    fn ask(&self, server: SocketAddr, host: &str) -> Option<Vec<IpAddr>> {
        let socket = std::net::UdpSocket::bind(if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).ok()?;
        bind(SOCKET(socket.as_raw_socket() as usize), self.index(server.is_ipv6()).ok()?, server.is_ipv6()).ok()?;
        socket.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
        socket.connect(server).ok()?;
        let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.subsec_nanos() as u16;
        socket.send(&build_a_query(host, id)?).ok()?;
        let mut buffer = [0; 1500];
        let len = socket.recv(&mut buffer).ok()?;
        let answer = &buffer[..len];
        if len < 12 || answer[..2] != id.to_be_bytes() {
            return None;
        }
        let ips = extract_ipv4_answers(answer);
        (!ips.is_empty()).then(|| ips.into_iter().map(IpAddr::V4).collect())
    }
}

impl Egress for Protector {
    fn bind(&self, socket: socket2::SockRef<'_>, ipv6: bool) -> io::Result<()> {
        bind(SOCKET(socket.as_raw_socket() as usize), self.index(ipv6)?, ipv6)
    }
}

#[async_trait::async_trait]
impl SocketProtector for Protector {
    /// Семейство адресов здесь неизвестно, подходит любое из двух.
    fn protect(&self, socket: SocketHandle) -> Result<(), String> {
        let socket = SOCKET(socket.value() as usize);
        let v4 = self.index(false).and_then(|i| bind(socket, i, false));
        let v6 = self.index(true).and_then(|i| bind(socket, i, true));
        v4.or(v6).map_err(|e| e.to_string())
    }

    async fn protect_for_target(
        &self,
        socket: SocketHandle,
        remote: SocketAddr,
        _: DirectProtocol,
    ) -> Result<DirectEgressLease, String> {
        let ipv6 = remote.is_ipv6();
        self.index(ipv6)
            .and_then(|i| bind(SOCKET(socket.value() as usize), i, ipv6))
            .map_err(|e| e.to_string())?;
        Ok(DirectEgressLease::default())
    }

    fn endpoint_family_available(&self, endpoint: SocketAddr) -> Option<bool> {
        Some(self.index(endpoint.is_ipv6()).is_ok())
    }

    fn network_generation(&self) -> Option<u64> {
        Some(self.generation.load(Ordering::Acquire))
    }

    fn physical_dns_servers(&self) -> Vec<SocketAddr> {
        self.physical.read().unwrap().dns.clone()
    }

    /// Системный DNS уже смотрит в VPN, поэтому имена серверов узнаём сами и напрямую.
    fn resolve(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
        if let Ok(ip) = host.parse::<IpAddr>() {
            return Ok(vec![SocketAddr::new(ip, port)]);
        }
        let mut servers = self.physical_dns_servers();
        servers.truncate(3);
        servers.extend([SocketAddr::from(([1, 1, 1, 1], 53)), SocketAddr::from(([8, 8, 8, 8], 53))]);
        std::thread::scope(|scope| {
            let asked: Vec<_> = servers.iter().map(|s| scope.spawn(|| self.ask(*s, host))).collect();
            asked.into_iter().find_map(|a| a.join().ok().flatten())
        })
        .map(|ips| ips.into_iter().map(|ip| SocketAddr::new(ip, port)).collect())
        .ok_or_else(|| format!("DNS не ответил на запрос {host}"))
    }
}
