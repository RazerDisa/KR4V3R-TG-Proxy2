//! Какие имена (SNI) и порты принимает настоящий Cloudflare WARP. Нужна сеть: `-- --ignored`.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::BytesMut;
use kr4v3r::engine::TunWriter;
use kr4v3r::engine::bypass::{Bypass, Egress, FlowOwner};
use kr4v3r::engine::packet::Flow;
use kr4v3r::engine::session::Session;
use kr4v3r::settings::Settings;
use masquevpn::android_runtime::EngineStatusSnapshot;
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
async fn which_names_and_ports_work() {
    let options = RegistrationOptions {
        terms_accepted: true,
        model: "PC".into(),
        device_name: Some("test".into()),
        locale: "en_US".into(),
    };
    let identity = ConsumerRegistrationClient::new().unwrap().register(&options).await.unwrap();
    let names = [
        "speed.cloudflare.com", "www.cloudflare.com", "consumer-masque.cloudflareclient.com",
        "example.com", "www.microsoft.com", "www.google.com", "ozon.ru",
    ];
    let mut cases = Vec::new();
    for name in names {
        for transport in ["http3", "http2"] {
            cases.push((transport, name, 443));
        }
    }
    for port in [500, 1701, 4500, 4443, 8443, 8095] {
        cases.push(("http3", names[0], port));
    }
    for port in [4443, 8443] {
        cases.push(("http2", names[0], port));
    }
    for (transport, name, port) in cases {
        let config = Settings { transport: transport.into(), ..Default::default() }.engine_config();
        let mut profile = config.to_core_profile().unwrap();
        profile.endpoint.sni = name.into();
        profile.endpoint.port = port;
        profile.ip_policy = usque_core::IpPolicy::Ipv4Only;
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
        println!("CASE {transport} {name}:{port} connected={connected:?} data={data:?} {error}");
    }
}
