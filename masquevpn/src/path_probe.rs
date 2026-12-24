//! End-to-end check that packets really travel through the tunnel and back.
//!
//! `RuntimeHealth::Connected` only proves the MASQUE session with the edge is
//! alive. This probe sends tiny DNS queries as ordinary L3 packets through the
//! tunnel to several independent resolvers; any answer proves the data path.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use tokio::time::{Instant, sleep};
use tokio_util::sync::CancellationToken;

use crate::smart_dns::tunnel_tcp::InTunnelNetMux;
use crate::smart_dns::wire::build_a_query;

const PROBE_DOMAIN: &str = "example.com";
const PROBE_TARGETS: [Ipv4Addr; 3] = [
    Ipv4Addr::new(1, 1, 1, 1),
    Ipv4Addr::new(8, 8, 8, 8),
    Ipv4Addr::new(9, 9, 9, 9),
];
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
const OK_INTERVAL: Duration = Duration::from_secs(20);
const RETRY_INTERVAL: Duration = Duration::from_secs(1);
const NOT_CONNECTED_POLL: Duration = Duration::from_millis(500);

#[derive(Debug, Default)]
pub struct PathProbe {
    ok_count: AtomicU64,
    fail_streak: AtomicU32,
    rtt_ms: AtomicU32,
}

impl PathProbe {
    pub fn ok_count(&self) -> u64 {
        self.ok_count.load(Ordering::Relaxed)
    }

    pub fn fail_streak(&self) -> u32 {
        self.fail_streak.load(Ordering::Relaxed)
    }

    pub fn rtt_ms(&self) -> Option<u32> {
        (self.ok_count() > 0).then(|| self.rtt_ms.load(Ordering::Relaxed))
    }

    pub async fn run(
        self: Arc<Self>,
        mux: Arc<InTunnelNetMux>,
        is_connected: impl Fn() -> bool + Send,
        cancel: CancellationToken,
    ) {
        let mut txid = 0x4b52u16;
        loop {
            let pause = if is_connected() {
                txid = txid.wrapping_add(1);
                let started = Instant::now();
                let answered = tokio::select! {
                    biased;
                    _ = cancel.cancelled() => return,
                    answered = probe_once(&mux, txid) => answered,
                };
                if answered {
                    let rtt = started.elapsed().as_millis().clamp(1, u128::from(u32::MAX)) as u32;
                    self.rtt_ms.store(rtt, Ordering::Relaxed);
                    self.fail_streak.store(0, Ordering::Relaxed);
                    self.ok_count.fetch_add(1, Ordering::Relaxed);
                    OK_INTERVAL
                } else if is_connected() {
                    self.fail_streak.fetch_add(1, Ordering::Relaxed);
                    RETRY_INTERVAL
                } else {
                    NOT_CONNECTED_POLL
                }
            } else {
                // The transport is already reconnecting by itself.
                self.fail_streak.store(0, Ordering::Relaxed);
                NOT_CONNECTED_POLL
            };
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return,
                _ = sleep(pause) => {}
            }
        }
    }
}

async fn probe_once(mux: &InTunnelNetMux, txid: u16) -> bool {
    let Some(query) = build_a_query(PROBE_DOMAIN, txid) else {
        return false;
    };
    let ask = |ip: Ipv4Addr| {
        let query = &query;
        async move {
            // The outer timeout also covers a send blocked on a stuck tunnel.
            let reply = tokio::time::timeout(
                PROBE_TIMEOUT,
                mux.query_udp(SocketAddrV4::new(ip, 53), query, PROBE_TIMEOUT),
            )
            .await;
            matches!(reply, Ok(Ok(wire)) if is_answer(&wire, txid))
        }
    };
    let [a, b, c] = PROBE_TARGETS.map(ask);
    tokio::pin!(a, b, c);
    let (mut a_done, mut b_done, mut c_done) = (false, false, false);
    while !(a_done && b_done && c_done) {
        let answered = tokio::select! {
            ok = &mut a, if !a_done => { a_done = true; ok }
            ok = &mut b, if !b_done => { b_done = true; ok }
            ok = &mut c, if !c_done => { c_done = true; ok }
        };
        if answered {
            return true;
        }
    }
    false
}

/// Any DNS response to our query counts, whatever its RCODE is.
fn is_answer(wire: &[u8], txid: u16) -> bool {
    wire.len() >= 12 && wire[..2] == txid.to_be_bytes() && wire[2] & 0x80 != 0
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use bytes::Bytes;

    use super::*;
    use crate::smart_dns::tunnel_tcp::L3PacketSink;
    use crate::smart_dns::wire::build_udp_ip_packet;

    /// Fake far end of the tunnel: answers DNS or silently drops everything.
    struct FarEnd {
        mux: Mutex<Option<Arc<InTunnelNetMux>>>,
        answering: AtomicBool,
        only: Option<Ipv4Addr>,
        sent: AtomicU32,
    }

    #[async_trait::async_trait]
    impl L3PacketSink for FarEnd {
        async fn send_l3(&self, packet: Bytes) -> Result<(), String> {
            self.sent.fetch_add(1, Ordering::Relaxed);
            let src = Ipv4Addr::new(packet[12], packet[13], packet[14], packet[15]);
            let dst = Ipv4Addr::new(packet[16], packet[17], packet[18], packet[19]);
            if !self.answering.load(Ordering::Relaxed) || self.only.is_some_and(|ip| ip != dst) {
                return Ok(());
            }
            let port = u16::from_be_bytes([packet[20], packet[21]]);
            let mut reply = packet[28..].to_vec();
            reply[2] |= 0x80;
            let raw = build_udp_ip_packet(dst.into(), 53, src.into(), port, &reply);
            let mux = self.mux.lock().unwrap().clone().unwrap();
            assert!(mux.try_consume_inbound(&raw));
            Ok(())
        }
    }

    fn tunnel(answering: bool, only: Option<Ipv4Addr>) -> (Arc<FarEnd>, Arc<InTunnelNetMux>) {
        let far = Arc::new(FarEnd {
            mux: Mutex::new(None),
            answering: AtomicBool::new(answering),
            only,
            sent: AtomicU32::new(0),
        });
        let mux = InTunnelNetMux::new(Ipv4Addr::new(172, 16, 0, 2), far.clone());
        *far.mux.lock().unwrap() = Some(mux.clone());
        (far, mux)
    }

    #[tokio::test(start_paused = true)]
    async fn working_path_is_confirmed_even_by_a_single_resolver() {
        for only in [None, Some(PROBE_TARGETS[2])] {
            let (_far, mux) = tunnel(true, only);
            assert!(probe_once(&mux, 7).await);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn connected_session_that_drops_packets_is_reported_and_recovers() {
        let (far, mux) = tunnel(true, None);
        let probe = Arc::new(PathProbe::default());
        let cancel = CancellationToken::new();
        let task = tokio::spawn(probe.clone().run(mux, || true, cancel.clone()));

        sleep(Duration::from_secs(1)).await;
        assert_eq!((probe.ok_count(), probe.fail_streak()), (1, 0));
        assert!(probe.rtt_ms().is_some());

        far.answering.store(false, Ordering::Relaxed);
        sleep(Duration::from_secs(36)).await;
        assert!(probe.fail_streak() >= 3, "streak {}", probe.fail_streak());
        assert_eq!(probe.ok_count(), 1);

        far.answering.store(true, Ordering::Relaxed);
        sleep(Duration::from_secs(6)).await;
        assert_eq!((probe.ok_count(), probe.fail_streak()), (2, 0));

        cancel.cancel();
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn stays_quiet_while_transport_is_reconnecting() {
        let (far, mux) = tunnel(true, None);
        let probe = Arc::new(PathProbe::default());
        let cancel = CancellationToken::new();
        let task = tokio::spawn(probe.clone().run(mux, || false, cancel.clone()));
        sleep(Duration::from_secs(30)).await;
        assert_eq!(far.sent.load(Ordering::Relaxed), 0);
        assert_eq!((probe.ok_count(), probe.fail_streak()), (0, 0));
        cancel.cancel();
        task.await.unwrap();
    }

    #[test]
    fn rejects_queries_and_foreign_replies() {
        let query = build_a_query(PROBE_DOMAIN, 7).unwrap();
        assert!(!is_answer(&query, 7));
        let mut reply = query;
        reply[2] |= 0x80;
        assert!(is_answer(&reply, 7));
        assert!(!is_answer(&reply, 8));
    }
}
