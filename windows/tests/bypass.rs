//! Обход VPN на настоящих сокетах: клиент — отдельный стек TCP, сервер — обычный сокет.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use bytes::BytesMut;
use kr4v3r::engine::TunWriter;
use kr4v3r::engine::bypass::{Bypass, Egress, FlowOwner};
use kr4v3r::engine::packet::{self, Flow, RST};
use masquevpn::smart_dns::wire::build_udp_ip_packet;
use smoltcp::iface::{Config, Interface, PollResult, SocketSet};
use smoltcp::phy::{Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

const CLIENT: &str = "172.16.0.2";

struct Tun(mpsc::UnboundedSender<Vec<u8>>);
impl TunWriter for Tun {
    fn write(&self, packet: &[u8]) {
        let _ = self.0.send(packet.to_vec());
    }
}
struct Owner {
    excluded: AtomicBool,
    asked: AtomicUsize,
}
impl FlowOwner for Owner {
    fn any(&self) -> bool {
        true
    }
    fn is_excluded(&self, _: &Flow) -> bool {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.excluded.load(Ordering::SeqCst)
    }
}
struct Direct;
impl Egress for Direct {
    fn bind(&self, _: socket2::SockRef<'_>, _: bool) -> io::Result<()> {
        Ok(())
    }
}

fn setup(excluded: bool) -> (Arc<Bypass>, Arc<Owner>, mpsc::UnboundedReceiver<Vec<u8>>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let owner = Arc::new(Owner { excluded: AtomicBool::new(excluded), asked: AtomicUsize::new(0) });
    (Bypass::new(owner.clone(), Arc::new(Direct), Arc::new(Tun(tx)), 1280), owner, rx)
}

struct Wire {
    incoming: mpsc::UnboundedReceiver<Vec<u8>>,
    bypass: Arc<Bypass>,
}
struct R(Vec<u8>);
struct T(Arc<Bypass>);
impl RxToken for R {
    fn consume<X, F: FnOnce(&[u8]) -> X>(self, f: F) -> X {
        f(&self.0)
    }
}
impl TxToken for T {
    fn consume<X, F: FnOnce(&mut [u8]) -> X>(self, len: usize, f: F) -> X {
        let mut b = BytesMut::zeroed(len);
        let x = f(&mut b);
        assert!(self.0.route(b).is_empty(), "excluded traffic leaked into the VPN");
        x
    }
}
impl Device for Wire {
    type RxToken<'a> = R;
    type TxToken<'a> = T;
    fn receive(&mut self, _: Instant) -> Option<(R, T)> {
        self.incoming.try_recv().ok().map(|p| (R(p), T(self.bypass.clone())))
    }
    fn transmit(&mut self, _: Instant) -> Option<T> {
        Some(T(self.bypass.clone()))
    }
    fn capabilities(&self) -> DeviceCapabilities {
        let mut c = DeviceCapabilities::default();
        c.medium = Medium::Ip;
        c.max_transmission_unit = 1280;
        c
    }
}

fn client(wire: &mut Wire, server: SocketAddr) -> (Interface, SocketSet<'static>, smoltcp::iface::SocketHandle) {
    let mut iface = Interface::new(Config::new(HardwareAddress::Ip), wire, Instant::now());
    let v6: IpAddr = "2606:4700:110::2".parse().unwrap();
    iface.update_ip_addrs(|a| {
        a.push(IpCidr::new(CLIENT.parse::<IpAddr>().unwrap().into(), 32)).unwrap();
        a.push(IpCidr::new(v6.into(), 128)).unwrap();
    });
    iface.routes_mut().add_default_ipv6_route("2606:4700:110::1".parse().unwrap()).unwrap();
    iface.routes_mut().add_default_ipv4_route("172.16.0.1".parse().unwrap()).unwrap();
    let mut sockets = SocketSet::new(vec![]);
    let buffer = || tcp::SocketBuffer::new(vec![0; 65_535]);
    let handle = sockets.add(tcp::Socket::new(buffer(), buffer()));
    let remote: (IpAddress, u16) = (server.ip().into(), server.port());
    sockets.get_mut::<tcp::Socket>(handle).connect(iface.context(), remote, 50_000).unwrap();
    (iface, sockets, handle)
}

#[tokio::test(flavor = "multi_thread")]
async fn large_tcp_transfer_survives_both_ways_and_closes() {
    const SIZE: usize = 5_000_000;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = listener.local_addr().unwrap();
    // Сервер отвечает только после того, как клиент закрыл свою сторону.
    let echo = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).await.unwrap();
        s.write_all(&all).await.unwrap();
        all.len()
    });
    let data: Vec<u8> = (0..SIZE).map(|i| (i * 7 % 251) as u8).collect();
    let (bypass, _, incoming) = setup(true);
    let mut wire = Wire { incoming, bypass };
    let (mut iface, mut sockets, handle) = client(&mut wire, server);
    let (mut sent, mut got) = (0, Vec::new());
    tokio::time::timeout(Duration::from_secs(40), async {
        loop {
            iface.poll(Instant::now(), &mut wire, &mut sockets);
            while iface.poll_egress(Instant::now(), &mut wire, &mut sockets) != PollResult::None {}
            let s = sockets.get_mut::<tcp::Socket>(handle);
            if s.can_send() && sent < SIZE {
                sent += s.send_slice(&data[sent..]).unwrap();
                if sent == SIZE {
                    s.close();
                }
            }
            while s.can_recv() {
                s.recv(|b| {
                    got.extend_from_slice(b);
                    (b.len(), ())
                })
                .unwrap();
            }
            if matches!(s.state(), tcp::State::Closed | tcp::State::TimeWait) {
                break;
            }
            tokio::time::sleep(Duration::from_micros(200)).await;
        }
    })
    .await
    .expect("transfer finishes");
    assert_eq!(echo.await.unwrap(), SIZE);
    assert!(got == data, "{} of {SIZE} bytes came back", got.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_server_is_reported_to_the_program_at_once() {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let (bypass, _, incoming) = setup(true);
    let mut wire = Wire { incoming, bypass };
    let (mut iface, mut sockets, handle) = client(&mut wire, free);
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            iface.poll(Instant::now(), &mut wire, &mut sockets);
            if sockets.get_mut::<tcp::Socket>(handle).state() == tcp::State::Closed {
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("connection is reset");
}

#[tokio::test(flavor = "multi_thread")]
async fn ipv6_connections_are_relayed_too() {
    let Ok(listener) = tokio::net::TcpListener::bind("[::1]:0").await else {
        eprintln!("no IPv6 here, skipped");
        return;
    };
    let server = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        s.write_all(b"hello").await.unwrap();
    });
    let (bypass, _, incoming) = setup(true);
    let mut wire = Wire { incoming, bypass };
    let (mut iface, mut sockets, handle) = client(&mut wire, server);
    let got = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            iface.poll(Instant::now(), &mut wire, &mut sockets);
            let s = sockets.get_mut::<tcp::Socket>(handle);
            if s.can_recv() {
                return s.recv(|b| (b.len(), b.to_vec())).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .expect("answer arrives");
    assert_eq!(got, b"hello");
}

fn udp(to: SocketAddr, payload: &[u8]) -> BytesMut {
    BytesMut::from(&build_udp_ip_packet(CLIENT.parse().unwrap(), 40_000, to.ip(), to.port(), payload)[..])
}

#[tokio::test]
async fn udp_goes_direct_and_the_answer_returns_to_the_same_port() {
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let (bypass, owner, mut tun) = setup(true);
    for _ in 0..3 {
        assert!(bypass.route(udp(addr, b"ping")).is_empty());
    }
    assert_eq!(owner.asked.load(Ordering::SeqCst), 1, "the owner is looked up once per port");
    let mut buffer = [0; 64];
    let (n, from) = server.recv_from(&mut buffer).await.unwrap();
    assert_eq!(&buffer[..n], b"ping");
    server.send_to(b"pong", from).await.unwrap();
    let reply = tun.recv().await.unwrap();
    let parsed = packet::parse(&reply).unwrap();
    assert_eq!(parsed.flow.src, addr);
    assert_eq!(parsed.flow.dst, format!("{CLIENT}:40000").parse().unwrap());
    assert_eq!(parsed.udp_payload(), b"pong");
}

fn fragments(whole: &[u8]) -> Vec<BytesMut> {
    whole[20..]
        .chunks(1200)
        .enumerate()
        .map(|(i, chunk)| {
            let mut p = BytesMut::from(&whole[..20]);
            p.extend_from_slice(chunk);
            let last = (i + 1) * 1200 >= whole.len() - 20;
            let field = (i * 150) as u16 | if last { 0 } else { 0x2000 };
            let len = p.len() as u16;
            p[2..4].copy_from_slice(&len.to_be_bytes());
            p[4..6].copy_from_slice(&[1, 2]);
            p[6..8].copy_from_slice(&field.to_be_bytes());
            p
        })
        .collect()
}

#[tokio::test]
async fn long_datagram_cut_by_windows_is_joined_or_left_alone() {
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let payload: Vec<u8> = (0..3000u32).map(|i| i as u8).collect();
    let mut parts = fragments(&udp(addr, &payload));
    assert_eq!(parts.len(), 3);
    parts.reverse();
    let (bypass, ..) = setup(true);
    for p in parts.clone() {
        assert!(bypass.route(p).is_empty());
    }
    let mut buffer = vec![0; 4000];
    let (n, _) = tokio::time::timeout(Duration::from_secs(2), server.recv_from(&mut buffer)).await.unwrap().unwrap();
    assert_eq!(buffer[..n], payload);

    let (vpn, ..) = setup(false);
    let passed: Vec<_> = parts.clone().into_iter().flat_map(|p| vpn.route(p)).collect();
    assert_eq!(passed, parts, "a program inside the VPN keeps every piece");
}

#[tokio::test]
async fn ordinary_programs_stay_in_the_vpn_and_list_changes_apply_at_once() {
    let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
    let (bypass, owner, mut tun) = setup(false);
    assert_eq!(bypass.route(udp(addr, b"x")).len(), 1);
    owner.excluded.store(true, Ordering::SeqCst);
    assert_eq!(bypass.route(udp(addr, b"x")).len(), 1, "cached");
    bypass.reset();
    assert!(bypass.route(udp(addr, b"x")).is_empty());

    // Соединение, начатое до исключения, обрывается, и программа открывает его заново напрямую.
    let mut ack = BytesMut::zeroed(40);
    ack[0] = 0x45;
    ack[3] = 40;
    ack[9] = 6;
    ack[12..16].copy_from_slice(&[172, 16, 0, 2]);
    ack[16..20].copy_from_slice(&[127, 0, 0, 1]);
    ack[20..24].copy_from_slice(&[0, 80, 0, 81]);
    ack[32] = 0x50;
    ack[33] = 0x10;
    assert!(bypass.route(ack).is_empty());
    let reset = tun.recv().await.unwrap();
    assert_eq!(packet::parse(&reset).unwrap().tcp_flags() & RST, RST);
}
