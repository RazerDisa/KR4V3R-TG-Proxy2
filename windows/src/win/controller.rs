//! Сердце службы: держит VPN включённым, пока этого хочет пользователь.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use masquevpn::android_runtime::EngineStatusSnapshot;
use masquevpn::smart_dns::{VIRTUAL_DNS_V4, VIRTUAL_DNS_V6};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use usque_core::{ConsumerRegistrationClient, RegistrationOptions, WarpIdentity, parse_manual_warp_secret};
use usque_transport::{
    EndpointPinRefresher, MasqueTlsIdentity, SocketProtector, TransportError,
    refresh_endpoint_pin_over_protected_socket,
};

use super::dns_guard::DnsGuard;
use super::net;
use super::owner::Owner;
use super::protector::Protector;
use super::tun::Tun;
use crate::engine::bypass::Bypass;
use crate::engine::session::Session;
use crate::health::{HealthPolicy, Phase};
use crate::ipc::{Request, Response, Status};
use crate::log;
use crate::settings::Settings;

const MTU: u16 = 1280;

pub struct Controller {
    dir: PathBuf,
    settings: Mutex<Settings>,
    status: Mutex<Status>,
    wanted: watch::Sender<bool>,
    /// Растёт, когда надо подключиться заново с новыми настройками.
    restart: watch::Sender<u64>,
    /// Каким путём (имя, порт) идти к серверу. Сработавший запоминается на диске.
    route: AtomicU32,
    owner: Arc<Owner>,
    bypass: Mutex<Option<Arc<Bypass>>>,
}

/// Запись через временный файл: обрыв питания не оставит половину настроек.
fn save(path: &Path, data: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, data)
        .and_then(|_| std::fs::rename(&temp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

impl Controller {
    pub fn new(dir: PathBuf) -> Arc<Self> {
        let settings: Settings = std::fs::read(dir.join("settings.json"))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        let settings = settings.sanitized();
        // Метка остаётся, только если служба упала с включённым VPN.
        let crashed = dir.join("active").exists();
        if crashed {
            log!("Прошлый запуск оборвался, VPN включается снова");
        }
        let owner = Arc::new(Owner::default());
        owner.set(settings.selected_files());
        Arc::new(Self {
            wanted: watch::Sender::new(settings.autoconnect || crashed),
            restart: watch::Sender::new(0),
            status: Mutex::new(Status { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() }),
            settings: Mutex::new(settings),
            bypass: Mutex::new(None),
            route: AtomicU32::new(
                std::fs::read_to_string(dir.join("route")).ok().and_then(|r| r.trim().parse().ok()).unwrap_or(0),
            ),
            owner,
            dir,
        })
    }

    pub fn handle(&self, request: Request) -> Response {
        match request {
            Request::Status => {
                let mut status = self.status.lock().unwrap().clone();
                status.wanted = *self.wanted.borrow();
                return Response::Status { status };
            }
            Request::Connect => {
                self.wanted.send_replace(true);
            }
            Request::Disconnect => {
                self.wanted.send_replace(false);
            }
            Request::GetSettings => {
                return Response::Settings { settings: self.settings.lock().unwrap().clone() };
            }
            Request::SetSettings { settings } => {
                let new = settings.sanitized();
                let raw = serde_json::to_vec_pretty(&new).unwrap_or_default();
                if let Err(message) = save(&self.dir.join("settings.json"), &raw) {
                    return Response::Error { message };
                }
                let old = std::mem::replace(&mut *self.settings.lock().unwrap(), new.clone());
                if old.selected_files() != new.selected_files() {
                    self.owner.set(new.selected_files());
                    if let Some(bypass) = &*self.bypass.lock().unwrap() {
                        bypass.reset();
                    }
                    match new.selected_files().len() {
                        0 => log!("Через VPN идут все программы"),
                        n => log!("Через VPN идут только выбранные программы: {n}"),
                    }
                }
                if old.needs_reconnect(&new) {
                    self.restart.send_modify(|n| *n += 1);
                }
                return Response::Settings { settings: new };
            }
            Request::Logs => return Response::Logs { lines: crate::log::lines() },
            Request::ResetIdentity => {
                let _ = std::fs::remove_file(self.dir.join("identity.json"));
                log!("Ключ WARP удалён, при подключении будет получен новый");
                self.restart.send_modify(|n| *n += 1);
            }
        }
        Response::Ok
    }

    fn next_route(&self) {
        let next = (self.route.load(Ordering::Relaxed) + 1) % masquevpn::ROUTES.len() as u32;
        self.route.store(next, Ordering::Relaxed);
        log!("Пробую другой путь к серверу: {next}");
    }

    fn set_status(&self, change: impl FnOnce(&mut Status)) {
        change(&mut self.status.lock().unwrap());
    }

    /// Работает всю жизнь службы.
    pub async fn supervise(self: Arc<Self>, stop: CancellationToken) {
        let mut wanted = self.wanted.subscribe();
        let marker = self.dir.join("active");
        loop {
            self.set_status(|s| {
                *s = Status { version: std::mem::take(&mut s.version), ..Default::default() }
            });
            let _ = std::fs::remove_file(&marker);
            tokio::select! {
                biased;
                _ = stop.cancelled() => return,
                _ = wanted.wait_for(|w| *w) => {}
            }
            let _ = std::fs::write(&marker, b"");
            log!("Подключение");
            let cancel = stop.child_token();
            let mut restart = self.restart.subscribe();
            let vpn = self.hold(&cancel);
            tokio::pin!(vpn);
            let mut finished = false;
            let again = tokio::select! {
                _ = &mut vpn => { finished = true; false }
                _ = stop.cancelled() => false,
                _ = wanted.wait_for(|w| !*w) => false,
                _ = restart.changed() => true,
            };
            // Дать движку закрыть соединение, но не держать остановку службы.
            cancel.cancel();
            if !finished {
                let _ = tokio::time::timeout(Duration::from_secs(5), &mut vpn).await;
            }
            log!("{}", if again { "Переподключение с новыми настройками" } else { "VPN выключен" });
        }
    }

    /// Возвращается только после отмены: любые сбои — повод попробовать ещё раз.
    async fn hold(&self, cancel: &CancellationToken) {
        let mut failures = 0u32;
        while !cancel.is_cancelled() {
            let started = Instant::now();
            if let Err(error) = self.attempt(cancel).await {
                log!("Ошибка: {error}");
                self.set_status(|s| {
                    s.phase = Phase::Connecting;
                    s.error = Some(error);
                });
            }
            failures = if started.elapsed() > Duration::from_secs(120) { 0 } else { failures + 1 };
            let pause = Duration::from_secs(u64::from(2 * failures).clamp(2, 30));
            tokio::select! {
                _ = cancel.cancelled() => {}
                _ = tokio::time::sleep(pause) => {}
            }
        }
    }

    async fn identity(&self, cancel: &CancellationToken) -> Result<WarpIdentity, String> {
        let path = self.dir.join("identity.json");
        if let Ok(raw) = std::fs::read_to_string(&path) {
            match parse_manual_warp_secret(&raw) {
                Ok(identity) => return Ok(identity),
                Err(e) => log!("Сохранённый ключ повреждён ({e}), получаю новый"),
            }
        }
        log!("Получаю ключ Cloudflare WARP");
        let register = async {
            let client = ConsumerRegistrationClient::new().map_err(|e| e.to_string())?;
            let options = RegistrationOptions {
                terms_accepted: true,
                model: "PC".into(),
                device_name: Some("KR4V3R-Windows".into()),
                locale: "en_US".into(),
            };
            client.register(&options).await.map_err(|e| e.to_string())
        };
        let identity = tokio::select! {
            _ = cancel.cancelled() => return Err("отменено".into()),
            result = register => result.map_err(|e| format!("не удалось получить ключ WARP: {e}"))?,
        };
        let secret = identity.to_portable_secret_json().map_err(|e| e.to_string())?;
        save(&path, secret.as_bytes())?;
        Ok(identity)
    }

    async fn attempt(&self, cancel: &CancellationToken) -> Result<(), String> {
        self.set_status(|s| s.phase = Phase::Connecting);
        while !net::physical(0).online() {
            self.set_status(|s| s.phase = Phase::NoNetwork);
            tokio::select! {
                _ = cancel.cancelled() => return Ok(()),
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
        }
        let identity = self.identity(cancel).await?;
        let settings = self.settings.lock().unwrap().clone();
        let mut config = settings.engine_config();
        let dns = config.to_smart_dns_config()?;

        let (tun, mut from_tun) = tokio::task::spawn_blocking(Tun::open).await.map_err(|e| e.to_string())??;
        let luid = tun.luid();
        let addresses: [IpAddr; 2] = [identity.assigned_ipv4.into(), identity.assigned_ipv6.into()];
        net::configure(luid, addresses[0], MTU.into())?;
        // На компьютерах с выключенным IPv6 его просто не будет.
        let ipv6 = net::configure(luid, addresses[1], MTU.into())
            .inspect_err(|e| log!("IPv6 недоступен: {e}"))
            .is_ok();
        let protector = Arc::new(Protector::new(net::physical(luid)));
        let writer = tun.writer();
        let bypass = Bypass::new(
            Arc::clone(&self.owner) as _,
            Arc::clone(&protector) as _,
            writer.clone(),
            MTU.into(),
        );
        *self.bypass.lock().unwrap() = Some(Arc::clone(&bypass));
        let refresher = Arc::new(Refresher {
            identity: tokio::sync::Mutex::new(identity),
            path: self.dir.join("identity.json"),
        });

        let mut policy = HealthPolicy::default();
        let clock = Instant::now();
        let mut guard: Option<DnsGuard> = None;
        let mut phase = Phase::Connecting;
        // Блок async нужен, чтобы любая ошибка внутри дошла до уборки ниже.
        let result: Result<(), String> = async { loop {
            if cancel.is_cancelled() {
                return Ok(());
            }
            // Движок мог обновить ключ сервера, каждый сеанс берёт свежий.
            let (tls, assigned_ipv4) = {
                let identity = refresher.identity.lock().await;
                let tls = MasqueTlsIdentity::from_warp_identity(&identity).map_err(|e| e.to_string())?;
                (tls, identity.assigned_ipv4)
            };
            let snapshot = Arc::new(Mutex::new(EngineStatusSnapshot::preparing()));
            let scope = cancel.child_token();
            let session = Session {
                tls,
                assigned_ipv4,
                profile: {
                    config.route = self.route.load(Ordering::Relaxed);
                    config.to_core_profile()?
                },
                dns: dns.clone(),
                protector: Arc::clone(&protector) as _,
                refresher: Arc::clone(&refresher) as _,
                tun: writer.clone(),
                bypass: Arc::clone(&bypass),
                status: Arc::clone(&snapshot),
                cancel: scope.clone(),
            };
            let running = session.run(&mut from_tun);
            tokio::pin!(running);
            let mut ticker = tokio::time::interval(Duration::from_millis(500));
            let ended = loop {
                tokio::select! {
                    ended = &mut running => break ended,
                    _ = ticker.tick() => {}
                }
                if protector.update(net::physical(luid)) {
                    log!("Сеть компьютера изменилась");
                }
                let engine = snapshot.lock().unwrap().clone();
                let connected = engine.phase == "connected";
                if connected && guard.is_none() {
                    // Связь с сервером есть, теперь можно переводить на неё весь трафик.
                    guard = Some(DnsGuard::new(luid)?);
                    let mut servers: Vec<IpAddr> = vec![VIRTUAL_DNS_V4.into()];
                    if settings.dns_mode == "standard" {
                        servers = vec!["1.1.1.1".parse().unwrap(), "1.0.0.1".parse().unwrap()];
                    }
                    if ipv6 {
                        servers.push(if settings.dns_mode == "standard" {
                            "2606:4700:4700::1111".parse().unwrap()
                        } else {
                            VIRTUAL_DNS_V6.into()
                        });
                    }
                    let index = tun.index()?;
                    tokio::task::spawn_blocking(move || net::set_dns(index, &servers))
                        .await
                        .map_err(|e| e.to_string())??;
                    net::route_all(luid, false)?;
                    if ipv6 {
                        net::route_all(luid, true)?;
                    }
                    log!("Туннель установлен");
                }
                let now = clock.elapsed().as_millis() as u64;
                let (next, reconnect) = policy.evaluate(
                    connected,
                    engine.probe_ok_count,
                    engine.probe_fail_streak,
                    protector.online(),
                    now,
                );
                if next != phase {
                    log!("Состояние: {next:?}{}", engine.transport.as_deref().map(|t| format!(", {t}")).unwrap_or_default());
                    phase = next;
                    if next == Phase::On {
                        let route = self.route.load(Ordering::Relaxed).to_string();
                        let _ = save(&self.dir.join("route"), route.as_bytes());
                    }
                }
                self.publish(&engine, next);
                if reconnect {
                    log!("Данные через VPN не идут, переподключаюсь");
                    policy.on_reconnect(now);
                    self.next_route();
                    scope.cancel();
                }
            };
            match ended {
                Ok(()) => continue,
                // Адаптер уже принимает трафик: разбирать его нельзя, иначе данные пойдут мимо VPN.
                Err(e) if guard.is_some() => {
                    log!("Сеанс прерван: {e}");
                    self.next_route();
                    self.set_status(|s| {
                        s.phase = Phase::Connecting;
                        s.error = Some(e);
                    });
                    tokio::select! {
                        _ = cancel.cancelled() => {}
                        _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    }
                }
                Err(e) => {
                    self.next_route();
                    return Err(e);
                }
            }
        } }
        .await;
        self.bypass.lock().unwrap().take();
        bypass.reset();
        drop((bypass, writer));
        // Закрытие адаптера убирает его адреса, маршруты и DNS.
        let _ = tokio::task::spawn_blocking(move || {
            drop(from_tun);
            drop(tun);
            drop(guard);
        })
        .await;
        result
    }

    fn publish(&self, engine: &EngineStatusSnapshot, phase: Phase) {
        self.set_status(|s| {
            if phase == Phase::On {
                s.error = None;
                s.since_ms.get_or_insert_with(|| {
                    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
                });
            }
            s.phase = phase;
            s.tx = engine.tx_bytes;
            s.rx = engine.rx_bytes;
            s.rtt_ms = engine.probe_rtt_ms;
            s.transport = engine.transport.clone();
            s.dns = engine.active_dns_provider.clone();
            s.reconnects = engine.reconnect_count;
        });
    }
}

/// Cloudflare иногда меняет ключ сервера: получаем новый и сохраняем.
struct Refresher {
    identity: tokio::sync::Mutex<WarpIdentity>,
    path: PathBuf,
}

#[async_trait::async_trait]
impl EndpointPinRefresher for Refresher {
    async fn refresh(&self, protector: Arc<dyn SocketProtector>) -> Result<MasqueTlsIdentity, TransportError> {
        let mut id = self.identity.lock().await;
        let fresh = refresh_endpoint_pin_over_protected_socket(&id, None, protector).await?;
        let mut swap = (fresh.endpoint_pin, fresh.assigned_ipv4, fresh.assigned_ipv6);
        let mut exchange = |id: &mut WarpIdentity| {
            std::mem::swap(&mut id.endpoint_pin, &mut swap.0);
            std::mem::swap(&mut id.assigned_ipv4, &mut swap.1);
            std::mem::swap(&mut id.assigned_ipv6, &mut swap.2);
        };
        exchange(&mut id);
        let saved = MasqueTlsIdentity::from_warp_identity(&id).and_then(|tls| {
            let secret = id
                .to_portable_secret_json()
                .map_err(|e| TransportError::EndpointPinRefresh(e.to_string()))?;
            save(&self.path, secret.as_bytes()).map_err(TransportError::EndpointPinRefresh)?;
            Ok(tls)
        });
        if saved.is_err() {
            exchange(&mut id);
        }
        saved
    }
}
