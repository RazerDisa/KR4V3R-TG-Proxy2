//! Каждый путь к Cloudflare WARP (имя и порт) должен пропускать данные,
//! а умный DNS — найти сервер, через который открывается ChatGPT. Нужна сеть: `-- --ignored`.

use std::io;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::BytesMut;
use kr4v3r::engine::TunWriter;
use kr4v3r::engine::bypass::{Bypass, Egress, FlowOwner};
use kr4v3r::engine::packet::Flow;
use kr4v3r::engine::session::Session;
use kr4v3r::settings::Settings;
use masquevpn::android_runtime::EngineStatusSnapshot;
use masquevpn::smart_dns::VIRTUAL_DNS_V4;
use masquevpn::smart_dns::wire::{build_a_query, build_udp_ip_packet, extract_ipv4_answers};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use usque_core::{ConsumerRegistrationClient, RegistrationOptions};
use usque_transport::{EndpointPinRefresher, MasqueTlsIdentity, SocketProtector, TransportError};

struct Nothing;
impl TunWriter for Nothing {
    fn write(&self, _: &[u8]) {}
}
impl FlowOwner for Nothing {
    fn splits(&self) -> bool {
        false
    }
    fn is_direct(&self, _: &Flow) -> bool {
        false
    }
}
impl Egress for Nothing {
    fn bind(&self, _: socket2::SockRef<'_>, _: bool) -> io::Result<()> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl SocketProtector for Nothing {
    fn protect(&self, _: usque_transport::SocketHandle) -> Result<(), String> {
        Ok(())
    }
}
#[async_trait::async_trait]
impl EndpointPinRefresher for Nothing {
    async fn refresh(&self, _: Arc<dyn SocketProtector>) -> Result<MasqueTlsIdentity, TransportError> {
        Err(TransportError::EndpointPinRefresh("not in this test".into()))
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn every_route_passes_data() {
    let options = RegistrationOptions {
        terms_accepted: true,
        model: "PC".into(),
        device_name: Some("test".into()),
        locale: "en_US".into(),
    };
    let identity = ConsumerRegistrationClient::new().unwrap().register(&options).await.unwrap();
    let mut dead = Vec::new();
    for route in 0..masquevpn::ROUTES.len() as u32 {
        let mut config = Settings::default().engine_config();
        config.route = route;
        let profile = config.to_core_profile().unwrap();
        let (transport, name, port) = masquevpn::ROUTES[route as usize];
        assert_eq!((profile.endpoint.sni.as_str(), profile.endpoint.port), (name, port));
        let tun = Arc::new(Nothing);
        let status = Arc::new(Mutex::new(EngineStatusSnapshot::preparing()));
        let cancel = CancellationToken::new();
        let session = Session {
            tls: MasqueTlsIdentity::from_warp_identity(&identity).unwrap(),
            assigned_ipv4: identity.assigned_ipv4,
            profile,
            dns: config.to_smart_dns_config().unwrap(),
            protector: tun.clone(),
            refresher: tun.clone(),
            tun: tun.clone(),
            bypass: Bypass::new(tun.clone(), tun.clone(), tun, 1280),
            status: status.clone(),
            cancel: cancel.clone(),
        };
        let task = tokio::spawn(async move {
            let (_tx, mut rx) = mpsc::channel::<BytesMut>(8);
            session.run(&mut rx).await
        });
        let started = Instant::now();
        let mut connected = None;
        let mut data = None;
        while data.is_none() && started.elapsed() < Duration::from_secs(12) && !task.is_finished() {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let s = status.lock().unwrap().clone();
            if s.phase == "connected" && connected.is_none() {
                connected = Some(started.elapsed().as_millis());
            }
            if s.probe_ok_count > 0 {
                data = Some(started.elapsed().as_millis());
            }
        }
        cancel.cancel();
        let ended = tokio::time::timeout(Duration::from_secs(3), task).await;
        let error = match ended {
            Ok(Ok(Err(e))) => e,
            _ => String::new(),
        };
        println!("{route}: {transport:?} {name}:{port} connected={connected:?} data={data:?} {error}");
        if data.is_none() {
            dead.push(route);
        }
    }
    assert!(dead.is_empty(), "routes without data: {dead:?}");
}

#[derive(Default)]
struct Answers(Mutex<Vec<std::net::Ipv4Addr>>);
impl TunWriter for Answers {
    fn write(&self, packet: &[u8]) {
        if packet.len() > 28 {
            self.0.lock().unwrap().extend(extract_ipv4_answers(&packet[28..]));
        }
    }
}

/// Имя chatgpt.com, спрошенное внутри VPN, должно вести туда, где сайт открывается.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn smart_dns_finds_a_way_to_chatgpt() {
    tracing_subscriber::fmt().with_ansi(false).init();
    let options = RegistrationOptions {
        terms_accepted: true,
        model: "PC".into(),
        device_name: Some("test".into()),
        locale: "en_US".into(),
    };
    let identity = ConsumerRegistrationClient::new().unwrap().register(&options).await.unwrap();
    let config = Settings::default().engine_config();
    let (tun, stub) = (Arc::new(Answers::default()), Arc::new(Nothing));
    let status = Arc::new(Mutex::new(EngineStatusSnapshot::preparing()));
    let cancel = CancellationToken::new();
    let session = Session {
        tls: MasqueTlsIdentity::from_warp_identity(&identity).unwrap(),
        assigned_ipv4: identity.assigned_ipv4,
        profile: config.to_core_profile().unwrap(),
        dns: config.to_smart_dns_config().unwrap(),
        protector: stub.clone(),
        refresher: stub.clone(),
        tun: tun.clone(),
        bypass: Bypass::new(stub.clone(), stub.clone(), stub, 1280),
        status: status.clone(),
        cancel: cancel.clone(),
    };
    let (tx, mut rx) = mpsc::channel::<BytesMut>(8);
    let task = tokio::spawn(async move { session.run(&mut rx).await });
    // Самый медленный сервер успевает и ответить, и открыть сайт.
    tokio::time::sleep(Duration::from_secs(25)).await;
    let query = build_a_query("chatgpt.com", 7).unwrap();
    let packet = build_udp_ip_packet(IpAddr::V4(identity.assigned_ipv4), 40_000, IpAddr::V4(VIRTUAL_DNS_V4), 53, &query);
    tx.send(BytesMut::from(&packet[..])).await.unwrap();
    tokio::time::sleep(Duration::from_secs(10)).await;
    let provider = status.lock().unwrap().active_dns_provider.clone();
    println!("chatgpt.com -> {:?} by {provider:?}", tun.0.lock().unwrap());
    cancel.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(3), task).await;
    assert!(!tun.0.lock().unwrap().is_empty());
}
