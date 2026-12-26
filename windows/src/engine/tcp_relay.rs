//! Одно TCP-соединение программы, которой VPN не нужен: внутри адаптера его обслуживает
//! свой стек TCP, наружу оно идёт обычным сокетом мимо VPN.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::BytesMut;
use smoltcp::iface::{Config, Interface, PollResult, SocketSet};
use smoltcp::phy::{Checksum, Device, DeviceCapabilities, Medium, RxToken, TxToken};
use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{HardwareAddress, IpCidr, IpListenEndpoint};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::TunWriter;
use super::packet::Flow;

const BUFFER: usize = 128 * 1024;
const IDLE: Duration = Duration::from_secs(2 * 60 * 60);
/// Полузакрытое соединение не должно висеть вечно.
const HALF_CLOSED: Duration = Duration::from_secs(120);

struct Queue {
    rx: VecDeque<BytesMut>,
    tun: Arc<dyn TunWriter>,
    mtu: usize,
}

struct Rx(BytesMut);
struct Tx<'a>(&'a dyn TunWriter);

impl RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut buffer = vec![0; len];
        let result = f(&mut buffer);
        self.0.write(&buffer);
        result
    }
}

impl Device for Queue {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        self.rx.pop_front().map(|packet| (Rx(packet), Tx(&*self.tun)))
    }

    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&*self.tun))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ip;
        caps.max_transmission_unit = self.mtu;
        // Пакеты пришли из памяти этого же компьютера, проверять их незачем.
        caps.checksum.ipv4 = Checksum::Tx;
        caps.checksum.tcp = Checksum::Tx;
        caps
    }
}

fn would_block(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::WouldBlock
}

/// Работает, пока соединение живо. `syn` — первый пакет программы.
pub async fn run(
    flow: Flow,
    syn: BytesMut,
    mut packets: mpsc::Receiver<BytesMut>,
    upstream: TcpStream,
    tun: Arc<dyn TunWriter>,
    mtu: usize,
    cancel: CancellationToken,
) {
    let mut device = Queue { rx: VecDeque::from([syn]), tun, mtu };
    let mut iface = Interface::new(Config::new(HardwareAddress::Ip), &mut device, Instant::now());
    iface.update_ip_addrs(|addrs| {
        let _ = addrs.push(IpCidr::new(flow.dst.ip().into(), if flow.dst.is_ipv4() { 32 } else { 128 }));
    });
    let _ = match flow.dst.ip() {
        IpAddr::V4(ip) => iface.routes_mut().add_default_ipv4_route(ip).map(|_| ()),
        IpAddr::V6(ip) => iface.routes_mut().add_default_ipv6_route(ip).map(|_| ()),
    };
    let mut sockets = SocketSet::new(Vec::new());
    let mut socket = tcp::Socket::new(
        tcp::SocketBuffer::new(vec![0; BUFFER]),
        tcp::SocketBuffer::new(vec![0; BUFFER]),
    );
    socket.set_nagle_enabled(false);
    socket.set_ack_delay(None);
    if socket
        .listen(IpListenEndpoint { addr: Some(flow.dst.ip().into()), port: flow.dst.port() })
        .is_err()
    {
        return;
    }
    let handle = sockets.add(socket);
    let _ = upstream.set_nodelay(true);
    let mut upstream = Some(upstream);
    let mut upstream_eof = false;
    let mut upstream_shut = false;

    loop {
        iface.poll(Instant::now(), &mut device, &mut sockets);
        // poll() отправляет один сегмент за вызов, остальное ждало бы таймера.
        while iface.poll_egress(Instant::now(), &mut device, &mut sockets) != PollResult::None {}
        let socket = sockets.get_mut::<tcp::Socket>(handle);
        let mut progress = false;

        if let Some(stream) = &upstream {
            let mut failed = false;
            // Программа → интернет
            while socket.can_recv() {
                let mut blocked = false;
                let _ = socket.recv(|data| match stream.try_write(data) {
                    Ok(n) => {
                        progress |= n > 0;
                        (n, ())
                    }
                    Err(e) => {
                        blocked = true;
                        failed |= !would_block(&e);
                        (0, ())
                    }
                });
                if blocked {
                    break;
                }
            }
            // Интернет → программа
            while !upstream_eof && !failed && socket.can_send() {
                let mut blocked = false;
                let _ = socket.send(|buffer| match stream.try_read(buffer) {
                    Ok(0) => {
                        upstream_eof = true;
                        (0, ())
                    }
                    Ok(n) => {
                        progress = true;
                        (n, ())
                    }
                    Err(e) => {
                        blocked = true;
                        failed |= !would_block(&e);
                        (0, ())
                    }
                });
                if blocked {
                    break;
                }
            }
            if failed {
                socket.abort();
                progress = true;
            } else if upstream_eof && socket.may_send() {
                socket.close();
                progress = true;
            }
            // Программа закрыла свою сторону, а всё принятое уже отправлено.
            if !upstream_shut
                && !socket.may_recv()
                && !socket.can_recv()
                && !matches!(socket.state(), tcp::State::Listen | tcp::State::SynReceived)
            {
                upstream_shut = true;
                let _ = socket2::SockRef::from(stream).shutdown(std::net::Shutdown::Write);
            }
        }
        if progress {
            tokio::task::yield_now().await;
            continue;
        }
        match socket.state() {
            tcp::State::Closed | tcp::State::TimeWait => return,
            tcp::State::Listen => return,
            _ => {}
        }
        let want_write = socket.can_recv();
        let want_read = !upstream_eof && socket.can_send();
        let limit = if upstream_eof || upstream_shut { HALF_CLOSED } else { IDLE };
        let delay = iface
            .poll_delay(Instant::now(), &sockets)
            .map(|d| Duration::from_micros(d.total_micros()));
        let timer = delay.unwrap_or(limit).min(limit);

        tokio::select! {
            _ = cancel.cancelled() => {
                sockets.get_mut::<tcp::Socket>(handle).abort();
                iface.poll(Instant::now(), &mut device, &mut sockets);
                return;
            }
            packet = packets.recv() => {
                let Some(packet) = packet else { return };
                device.rx.push_back(packet);
                while device.rx.len() < 64 {
                    let Ok(packet) = packets.try_recv() else { break };
                    device.rx.push_back(packet);
                }
            }
            _ = async { upstream.as_ref().unwrap().writable().await }, if want_write && upstream.is_some() => {}
            _ = async { upstream.as_ref().unwrap().readable().await }, if want_read && upstream.is_some() => {}
            _ = tokio::time::sleep(timer) => {
                if delay.is_none_or(|d| d >= limit) {
                    sockets.get_mut::<tcp::Socket>(handle).abort();
                    iface.poll(Instant::now(), &mut device, &mut sockets);
                    upstream = None;
                    if upstream.is_none() { return; }
                }
            }
        }
    }
}
