//! Исключения: выбранные программы ходят в интернет мимо VPN.
//!
//! Драйвер ядра для этого не нужен. Все пакеты и так приходят в наш адаптер;
//! по порту видно, чья это программа, и её соединения мы ведём через обычную сеть.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::BytesMut;
use masquevpn::smart_dns::wire::build_udp_ip_packet;
use tokio::net::{TcpSocket, UdpSocket};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::packet::{self, Flow, SYN, ACK, TCP, UDP};
use super::{TunWriter, tcp_relay};

/// Спрашивает у системы, принадлежит ли соединение исключённой программе.
pub trait FlowOwner: Send + Sync + 'static {
    /// Есть ли вообще исключения: пустой список не должен ничего замедлять.
    fn any(&self) -> bool;
    fn is_excluded(&self, flow: &Flow) -> bool;
}

/// Привязывает сокет к настоящей сети, минуя адаптер VPN.
pub trait Egress: Send + Sync + 'static {
    fn bind(&self, socket: socket2::SockRef<'_>, ipv6: bool) -> io::Result<()>;
}

const DIAL_TIMEOUT: Duration = Duration::from_secs(10);
const TCP_CACHE: Duration = Duration::from_secs(300);
/// Порт UDP может быстро перейти к другой программе, поэтому решение живёт недолго.
const UDP_CACHE: Duration = Duration::from_secs(5);
const UDP_IDLE: Duration = Duration::from_secs(120);
const FRAGMENT_TTL: Duration = Duration::from_secs(10);
const MAX_FLOWS: usize = 4096;

struct Decision {
    excluded: bool,
    checked: Instant,
    used: Instant,
}

/// Начало длинной датаграммы, которую Windows разрезала под размер туннеля.
struct Fragments {
    excluded: Option<bool>,
    parts: Vec<BytesMut>,
    created: Instant,
}

#[derive(Default)]
struct State {
    decisions: HashMap<Flow, Decision>,
    tcp: HashMap<Flow, mpsc::Sender<BytesMut>>,
    udp: HashMap<SocketAddr, mpsc::Sender<(SocketAddr, Vec<u8>)>>,
    fragments: HashMap<[u8; 10], Fragments>,
    epoch: CancellationToken,
    last_prune: Option<Instant>,
}

pub struct Bypass {
    owner: Arc<dyn FlowOwner>,
    egress: Arc<dyn Egress>,
    tun: Arc<dyn TunWriter>,
    mtu: usize,
    state: Mutex<State>,
}

impl Bypass {
    pub fn new(
        owner: Arc<dyn FlowOwner>,
        egress: Arc<dyn Egress>,
        tun: Arc<dyn TunWriter>,
        mtu: usize,
    ) -> Arc<Self> {
        Arc::new(Self { owner, egress, tun, mtu, state: Mutex::default() })
    }

    /// Список исключений изменился: решения принимаются заново, старые обходы рвутся.
    pub fn reset(&self) {
        let mut state = self.state.lock().unwrap();
        state.epoch.cancel();
        *state = State::default();
    }

    /// Возвращает пакеты, которые должны идти в VPN. Остальное обход забирает себе.
    /// Вызывать внутри tokio.
    pub fn route(self: &Arc<Self>, packet: BytesMut) -> Vec<BytesMut> {
        if !self.owner.any() {
            return vec![packet];
        }
        if let Some(key) = fragment_key(&packet) {
            return self.route_fragment(key, packet);
        }
        let Some(parsed) = packet::parse(&packet) else { return vec![packet] };
        if !self.decide(&parsed.flow, parsed.flow.proto == TCP && parsed.tcp_flags() & (SYN | ACK) == SYN) {
            return vec![packet];
        }
        self.take(packet);
        Vec::new()
    }

    fn decide(&self, flow: &Flow, fresh: bool) -> bool {
        let now = Instant::now();
        // UDP: одно решение на локальный порт, куда бы он ни слал.
        let key = if flow.proto == UDP {
            Flow { dst: SocketAddr::new(flow.dst.ip(), 0), ..*flow }
        } else {
            *flow
        };
        let ttl = if flow.proto == UDP { UDP_CACHE } else { TCP_CACHE };
        {
            let mut state = self.state.lock().unwrap();
            prune(&mut state, now);
            if let Some(known) = state.decisions.get_mut(&key)
                && !fresh
                && now.duration_since(known.checked) < ttl
            {
                known.used = now;
                return known.excluded;
            }
            // Повтор SYN, пока мы ещё дозваниваемся.
            if state.tcp.contains_key(flow) {
                return true;
            }
        }
        let excluded = self.owner.is_excluded(flow);
        let mut state = self.state.lock().unwrap();
        state.decisions.insert(key, Decision { excluded, checked: now, used: now });
        excluded
    }

    fn take(self: &Arc<Self>, packet: BytesMut) {
        let Some(parsed) = packet::parse(&packet) else { return };
        let flow = parsed.flow;
        let mut state = self.state.lock().unwrap();
        if flow.proto == UDP {
            let datagram = (flow.dst, parsed.udp_payload().to_vec());
            let datagram = match state.udp.get(&flow.src) {
                Some(tx) => match tx.try_send(datagram) {
                    Err(mpsc::error::TrySendError::Closed(datagram)) => datagram,
                    _ => return,
                },
                None => datagram,
            };
            if state.udp.len() >= MAX_FLOWS {
                return;
            }
            let (tx, rx) = mpsc::channel(256);
            let _ = tx.try_send(datagram);
            state.udp.insert(flow.src, tx);
            tokio::spawn(udp_relay(Arc::clone(self), flow.src, rx, state.epoch.clone()));
            return;
        }
        let syn = parsed.tcp_flags() & (SYN | ACK) == SYN;
        if let Some(tx) = state.tcp.get(&flow) {
            // Переполнение похоже на потерю пакета: TCP программы повторит сам.
            let _ = tx.try_send(packet);
            return;
        }
        if !syn || state.tcp.len() >= MAX_FLOWS {
            let reset = packet::tcp_reset(&parsed);
            drop(state);
            if let Some(reset) = reset {
                self.tun.write(&reset);
            }
            return;
        }
        let (tx, rx) = mpsc::channel(512);
        state.tcp.insert(flow, tx);
        let (this, epoch) = (Arc::clone(self), state.epoch.clone());
        tokio::spawn(async move {
            this.tcp_flow(flow, packet, rx, epoch.clone()).await;
            // После reset() в таблице уже могут быть новые соединения с тем же ключом.
            if !epoch.is_cancelled() {
                this.state.lock().unwrap().tcp.remove(&flow);
            }
        });
    }

    async fn tcp_flow(
        &self,
        flow: Flow,
        syn: BytesMut,
        packets: mpsc::Receiver<BytesMut>,
        cancel: CancellationToken,
    ) {
        let dial = async {
            let socket = if flow.dst.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }?;
            self.egress.bind(socket2::SockRef::from(&socket), flow.dst.is_ipv6())?;
            socket.connect(flow.dst).await
        };
        let dialed = tokio::select! {
            _ = cancel.cancelled() => return,
            dialed = tokio::time::timeout(DIAL_TIMEOUT, dial) => dialed,
        };
        match dialed {
            Ok(Ok(upstream)) => {
                tcp_relay::run(flow, syn, packets, upstream, Arc::clone(&self.tun), self.mtu, cancel).await
            }
            // Сервер недоступен: программа должна сразу об этом узнать.
            _ => {
                if let Some(reset) = packet::parse(&syn).as_ref().and_then(packet::tcp_reset) {
                    self.tun.write(&reset);
                }
            }
        }
    }

    fn route_fragment(self: &Arc<Self>, key: [u8; 10], packet: BytesMut) -> Vec<BytesMut> {
        let first = u16::from_be_bytes([packet[6], packet[7]]) & 0x1fff == 0;
        let header = usize::from(packet[0] & 15) * 4;
        let decision = if first && packet.len() >= header + 8 && packet[9] == UDP {
            // Порты есть только в первом куске: разбираем его как отдельный пакет.
            let mut whole = packet.clone();
            whole[6..8].fill(0);
            packet::parse(&whole).map(|p| self.decide(&p.flow, false)).or(Some(false))
        } else if first {
            Some(false)
        } else {
            None
        };
        let mut state = self.state.lock().unwrap();
        if state.fragments.len() > 256 {
            state.fragments.clear();
        }
        let entry = state.fragments.entry(key).or_insert_with(|| Fragments {
            excluded: None,
            parts: Vec::new(),
            created: Instant::now(),
        });
        entry.excluded = entry.excluded.or(decision);
        entry.parts.push(packet);
        match entry.excluded {
            None => Vec::new(),
            Some(false) => std::mem::take(&mut entry.parts),
            Some(true) => {
                if let Some(whole) = reassemble(&mut entry.parts) {
                    state.fragments.remove(&key);
                    drop(state);
                    self.take(whole);
                }
                Vec::new()
            }
        }
    }
}

fn prune(state: &mut State, now: Instant) {
    if state.last_prune.is_some_and(|at| now.duration_since(at) < Duration::from_secs(10)) {
        return;
    }
    state.last_prune = Some(now);
    state.decisions.retain(|_, d| now.duration_since(d.used) < TCP_CACHE);
    state.udp.retain(|_, tx| !tx.is_closed());
    state.fragments.retain(|_, f| now.duration_since(f.created) < FRAGMENT_TTL);
}

fn fragment_key(packet: &[u8]) -> Option<[u8; 10]> {
    if packet.len() < 20
        || packet[0] >> 4 != 4
        || u16::from_be_bytes([packet[6], packet[7]]) & 0x3fff == 0
    {
        return None;
    }
    let mut key = [0; 10];
    key[..8].copy_from_slice(&packet[12..20]);
    key[8..].copy_from_slice(&packet[4..6]);
    Some(key)
}

/// Склеивает датаграмму, если пришли все куски.
fn reassemble(parts: &mut [BytesMut]) -> Option<BytesMut> {
    let info = |p: &BytesMut| {
        let field = u16::from_be_bytes([p[6], p[7]]);
        (usize::from(field & 0x1fff) * 8, field & 0x2000 != 0, usize::from(p[0] & 15) * 4)
    };
    parts.sort_by_key(|p| info(p).0);
    let mut whole = BytesMut::new();
    let mut body = 0;
    let mut finished = false;
    for part in parts.iter() {
        let (offset, more, header) = info(part);
        let total = usize::from(u16::from_be_bytes([part[2], part[3]]));
        if offset != body || total < header || total > part.len() {
            return None;
        }
        if whole.is_empty() {
            whole.extend_from_slice(&part[..header]);
        }
        whole.extend_from_slice(&part[header..total]);
        body += total - header;
        finished = !more;
    }
    let total = u16::try_from(whole.len()).ok()?;
    if !finished {
        return None;
    }
    whole[2..4].copy_from_slice(&total.to_be_bytes());
    whole[6..8].fill(0);
    Some(whole)
}

async fn udp_relay(
    bypass: Arc<Bypass>,
    client: SocketAddr,
    mut packets: mpsc::Receiver<(SocketAddr, Vec<u8>)>,
    cancel: CancellationToken,
) {
    let open = || -> io::Result<UdpSocket> {
        let socket = std::net::UdpSocket::bind(if client.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" })?;
        socket.set_nonblocking(true)?;
        bypass.egress.bind(socket2::SockRef::from(&socket), client.is_ipv6())?;
        UdpSocket::from_std(socket)
    };
    let Ok(socket) = open() else { return };
    let mut buffer = vec![0; 65_536];
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return,
            packet = packets.recv() => {
                let Some((to, data)) = packet else { return };
                let _ = socket.send_to(&data, to).await;
            }
            received = socket.recv_from(&mut buffer) => {
                // Windows сообщает здесь и о чужих ICMP-ошибках, это не повод закрываться.
                let Ok((len, from)) = received else { continue };
                if len > 65_000 { continue; }
                bypass.tun.write(&build_udp_ip_packet(
                    from.ip(), from.port(), client.ip(), client.port(), &buffer[..len],
                ));
            }
            _ = tokio::time::sleep(UDP_IDLE) => return,
        }
    }
}
