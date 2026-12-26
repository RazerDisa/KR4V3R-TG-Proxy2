//! Решает, работает ли VPN на самом деле и пора ли переподключаться.
//! Правила те же, что в Android-версии (`VpnHealthPolicy.kt`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Off,
    /// Движок устанавливает связь с сервером.
    Connecting,
    /// Связь с сервером есть, ответа из интернета ещё не было.
    Checking,
    On,
    /// На компьютере нет сети.
    NoNetwork,
    /// Туннель «подключён», но данные через него не идут.
    Broken,
}

pub const FAILURES_TO_BREAK: u32 = 3;

#[derive(Default)]
pub struct HealthPolicy {
    last_ok: u64,
    verified: bool,
    next_reconnect_ms: u64,
    pub failed_reconnects: u32,
}

impl HealthPolicy {
    pub fn evaluate(
        &mut self,
        connected: bool,
        ok_count: u64,
        fail_streak: u32,
        network: bool,
        now_ms: u64,
    ) -> (Phase, bool) {
        if !connected {
            return (if network { Phase::Connecting } else { Phase::NoNetwork }, false);
        }
        if ok_count > self.last_ok {
            self.last_ok = ok_count;
            self.verified = true;
            self.failed_reconnects = 0;
            self.next_reconnect_ms = 0;
        }
        if !network {
            return (Phase::NoNetwork, false);
        }
        if fail_streak >= FAILURES_TO_BREAK {
            self.verified = false;
            return (Phase::Broken, now_ms >= self.next_reconnect_ms);
        }
        (if self.verified { Phase::On } else { Phase::Checking }, false)
    }

    /// Вызывается перед переподключением: у нового сеанса счётчики начинаются с нуля.
    pub fn on_reconnect(&mut self, now_ms: u64) {
        self.next_reconnect_ms = now_ms + backoff_ms(self.failed_reconnects);
        self.failed_reconnects += 1;
        self.last_ok = 0;
        self.verified = false;
    }
}

pub fn backoff_ms(failed: u32) -> u64 {
    (20_000u64 << failed.min(3)).min(120_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_only_after_a_real_answer() {
        let mut p = HealthPolicy::default();
        assert_eq!(p.evaluate(false, 0, 0, true, 0).0, Phase::Connecting);
        assert_eq!(p.evaluate(true, 0, 0, true, 0).0, Phase::Checking);
        assert_eq!(p.evaluate(true, 1, 0, true, 0).0, Phase::On);
        assert_eq!(p.evaluate(true, 1, 2, true, 0), (Phase::On, false));
        assert_eq!(p.evaluate(true, 1, 3, true, 0), (Phase::Broken, true));
    }

    #[test]
    fn reconnects_back_off_until_the_link_returns() {
        let mut p = HealthPolicy::default();
        p.on_reconnect(0);
        assert_eq!(p.evaluate(true, 0, 3, true, 19_999), (Phase::Broken, false));
        assert_eq!(p.evaluate(true, 0, 3, true, 20_000), (Phase::Broken, true));
        p.on_reconnect(20_000);
        assert_eq!(p.evaluate(true, 0, 3, true, 59_999), (Phase::Broken, false));
        assert_eq!(p.evaluate(true, 1, 0, true, 60_000).0, Phase::On);
        assert_eq!(p.failed_reconnects, 0);
        assert_eq!(backoff_ms(99), 120_000);
    }

    #[test]
    fn missing_network_is_not_a_reason_to_reconnect() {
        let mut p = HealthPolicy::default();
        assert_eq!(p.evaluate(true, 0, 9, false, 0), (Phase::NoNetwork, false));
    }
}
