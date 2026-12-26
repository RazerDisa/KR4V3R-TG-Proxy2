//! Один сеанс VPN: движок MASQUE, умный DNS, проверка связи и обход для невыбранных программ.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use masquevpn::android_runtime::EngineStatusSnapshot;
use masquevpn::path_probe::PathProbe;
use masquevpn::smart_dns::resolver::SmartDnsEngine;
use masquevpn::smart_dns::tunnel_tcp::{InTunnelNetMux, L3PacketSink};
use masquevpn::smart_dns::wire::{
    FastDnsNatTable, OutboundDnsAction, inspect_outbound_packet, maybe_rewrite_inbound_fast_nat,
};
use masquevpn::smart_dns::{SmartDnsConfig, SmartDnsTelemetry, VIRTUAL_DNS_V4, VIRTUAL_DNS_V6};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use usque_core::{AddressFamily, Profile, Transport};
use usque_transport::{
    ConnectionTelemetry, EndpointPinRefresher, ManagedTunnelRuntime, ManagedTunnelSender,
    MasqueTlsIdentity, RuntimeHealth, SocketProtector,
};

use super::TunWriter;
use super::bypass::Bypass;
use super::packet;

struct Sink(ManagedTunnelSender);

#[async_trait::async_trait]
impl L3PacketSink for Sink {
    async fn send_l3(&self, packet: Bytes) -> Result<(), String> {
        self.0.send_owned_packet(packet).await.map_err(|e| e.to_string())
    }
}

pub struct Session {
    pub tls: MasqueTlsIdentity,
    pub assigned_ipv4: Ipv4Addr,
    pub profile: Profile,
    pub dns: SmartDnsConfig,
    pub protector: Arc<dyn SocketProtector>,
    pub refresher: Arc<dyn EndpointPinRefresher>,
    pub tun: Arc<dyn TunWriter>,
    pub bypass: Arc<Bypass>,
    pub status: Arc<Mutex<EngineStatusSnapshot>>,
    pub cancel: CancellationToken,
}

impl Session {
    /// Работает, пока сеанс не отменят или он не сломается. Очередь пакетов
    /// переживает переподключение, поэтому передаётся по ссылке.
    pub async fn run(self, from_tun: &mut mpsc::Receiver<BytesMut>) -> Result<(), String> {
        let Session { tls, assigned_ipv4, profile, dns, protector, refresher, tun, bypass, status, cancel } = self;
        *status.lock().unwrap() = EngineStatusSnapshot::preparing();
        let started = ManagedTunnelRuntime::start_with_telemetry(
            &profile,
            tls,
            Arc::clone(&protector),
            Some(refresher),
            ConnectionTelemetry::default(),
        );
        let mut tunnel = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Ok(()),
            _ = discard(from_tun, &bypass) => return Err("очередь адаптера закрыта".into()),
            started = started => started.map_err(|e| e.to_string())?,
        };
        let sender = tunnel.packet_sender().map_err(|e| e.to_string())?;
        // Все вспомогательные задачи сеанса гаснут вместе с ним.
        let scope = cancel.child_token();
        let _guard = scope.clone().drop_guard();

        let mux = InTunnelNetMux::new(assigned_ipv4, Arc::new(Sink(sender.clone())));
        let telemetry = SmartDnsTelemetry::new();
        let nat = FastDnsNatTable::new();
        let resolver = SmartDnsEngine::new(dns, Arc::clone(&mux), protector, Arc::clone(&telemetry))?;
        resolver.spawn_warmup(scope.clone());
        let (dns_tx, mut dns_rx) = mpsc::channel::<Bytes>(256);
        let probe = Arc::new(PathProbe::default());
        sync_status(&status, &tunnel, &telemetry, &probe);
        let probe_status = Arc::clone(&status);
        tokio::spawn(Arc::clone(&probe).run(
            Arc::clone(&mux),
            move || probe_status.lock().is_ok_and(|s| s.phase == "connected"),
            scope.clone(),
        ));

        let outbound = async {
            while let Some(packet) = from_tun.recv().await {
                let to_engine = match packet::dst_ip(&packet) {
                    Some(IpAddr::V4(ip)) if ip == VIRTUAL_DNS_V4 => vec![packet],
                    Some(IpAddr::V6(ip)) if ip == VIRTUAL_DNS_V6 => vec![packet],
                    Some(ip) if is_local(ip) => continue,
                    Some(_) => bypass.route(packet),
                    None => continue,
                };
                for packet in to_engine {
                    match inspect_outbound_packet(packet, resolver.config(), &nat) {
                        OutboundDnsAction::PassThrough(p) | OutboundDnsAction::FastNatForward(p) => {
                            sender.send_mut_packet(p).await.map_err(|e| e.to_string())?;
                        }
                        OutboundDnsAction::DropSilently => {}
                        OutboundDnsAction::ImmediateTunReply(reply) => tun.write(&reply),
                        OutboundDnsAction::ResolveViaSmartDns(query) => {
                            resolver.spawn_query(query, dns_tx.clone(), scope.clone());
                        }
                    }
                }
            }
            Err::<(), String>("адаптер VPN закрылся".into())
        };
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        let inbound = async {
            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        sync_status(&status, &tunnel, &telemetry, &probe);
                        if let Some(failure) = tunnel.failure() {
                            return Err::<(), String>(failure);
                        }
                    }
                    Some(reply) = dns_rx.recv() => tun.write(&reply),
                    packet = tunnel.receive_packet() => {
                        let packet = packet.map_err(|e| e.to_string())?;
                        if !mux.try_consume_inbound(&packet) {
                            tun.write(&maybe_rewrite_inbound_fast_nat(packet, &nat));
                        }
                    }
                }
            }
        };
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Ok(()),
            result = outbound => result,
            result = inbound => result,
        };
        scope.cancel();
        tunnel.shutdown().await;
        result
    }
}

/// Пока туннеля нет, пакеты в VPN девать некуда, но остальным программам он и не нужен.
async fn discard(from_tun: &mut mpsc::Receiver<BytesMut>, bypass: &Arc<Bypass>) {
    while let Some(packet) = from_tun.recv().await {
        if packet::dst_ip(&packet).is_some_and(|ip| !is_local(ip) && ip != VIRTUAL_DNS_V4 && ip != VIRTUAL_DNS_V6) {
            bypass.route(packet);
        }
    }
}

/// Широковещательный шум Windows (поиск принтеров, имён в сети) в туннель не нужен.
fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_multicast() || ip.is_broadcast() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_multicast() || ip.is_unicast_link_local(),
    }
}

fn sync_status(
    status: &Mutex<EngineStatusSnapshot>,
    tunnel: &ManagedTunnelRuntime,
    dns: &SmartDnsTelemetry,
    probe: &PathProbe,
) {
    let health = tunnel.health();
    let stats = tunnel.statistics();
    let path = health.path();
    let mut s = status.lock().unwrap();
    let h3 = path.transport == Transport::Http3;
    s.phase = match &health {
        RuntimeHealth::Connecting { .. } if h3 => "connecting_h3",
        RuntimeHealth::Connecting { .. } => "connecting_h2",
        RuntimeHealth::Connected { .. } => "connected",
        RuntimeHealth::Reconnecting { .. } => "reconnecting",
        RuntimeHealth::Failed { .. } => "error",
    }
    .into();
    s.transport = Some(if h3 { "http3" } else { "http2" }.into());
    s.endpoint_family = Some(if path.endpoint_family == AddressFamily::Ipv4 { "ipv4" } else { "ipv6" }.into());
    s.ipv4_available = path.ipv4_available;
    s.ipv6_available = path.ipv6_available;
    s.tx_bytes = stats.bytes_sent;
    s.rx_bytes = stats.bytes_received;
    s.reconnect_count = health.reconnect_count();
    s.active_dns_provider = dns.active_provider();
    s.dns_latency_ms = dns.last_rtt_ms();
    s.smart_dns_queries = dns.resolved_queries();
    s.probe_ok_count = probe.ok_count();
    s.probe_fail_streak = probe.fail_streak();
    s.probe_rtt_ms = probe.rtt_ms();
    if let RuntimeHealth::Failed { message, .. } = &health {
        s.error_message = Some(message.clone());
    }
}
