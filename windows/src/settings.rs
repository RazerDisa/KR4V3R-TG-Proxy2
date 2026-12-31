//! Настройки. Хранит их служба, меняет окно программы.

use masquevpn::StartConfigPayload;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Подключаться при включении компьютера.
    pub autoconnect: bool,
    /// auto | http3 | http2
    pub transport: String,
    /// full_custom | smart_ai | standard
    pub dns_mode: String,
    pub dns_preset: String,
    /// Через VPN идут только `programs`. Пустой список означает «все программы».
    pub only_selected: bool,
    pub programs: Vec<Program>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    /// Полный путь — для показа; сравнивается имя файла, чтобы обновление программы ничего не ломало.
    pub path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autoconnect: false,
            transport: "auto".into(),
            dns_mode: "full_custom".into(),
            dns_preset: "auto".into(),
            only_selected: true,
            programs: Vec::new(),
        }
    }
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).trim().to_lowercase()
}

impl Settings {
    /// Приводит присланное из окна к допустимому виду.
    pub fn sanitized(mut self) -> Self {
        let pick = |value: &mut String, allowed: &[&str]| {
            if !allowed.contains(&value.as_str()) {
                *value = allowed[0].into();
            }
        };
        pick(&mut self.transport, &["auto", "http3", "http2"]);
        pick(&mut self.dns_mode, &["full_custom", "smart_ai", "standard"]);
        pick(
            &mut self.dns_preset,
            &["auto", "webshift", "malw", "dns_ai", "magicdns", "astracat", "nullsproxy", "geohide"],
        );
        let mut seen = std::collections::HashSet::new();
        self.programs.retain(|e| {
            let file = file_name(&e.path);
            file.ends_with(".exe") && file.len() > 4 && e.path.len() < 1024 && e.name.len() < 256 && seen.insert(file)
        });
        self.programs.truncate(256);
        self
    }

    /// Имена файлов, которым нужен VPN. Пусто — он нужен всем.
    pub fn selected_files(&self) -> std::collections::HashSet<String> {
        if !self.only_selected {
            return Default::default();
        }
        self.programs.iter().map(|e| file_name(&e.path)).collect()
    }

    /// Нужно ли из-за изменения переподключать VPN. Список программ применяется на ходу.
    pub fn needs_reconnect(&self, new: &Self) -> bool {
        self.transport != new.transport || self.dns_mode != new.dns_mode || self.dns_preset != new.dns_preset
    }

    pub fn engine_config(&self) -> StartConfigPayload {
        serde_json::from_value(json!({
            "transport": self.transport,
            "congestionControl": "bbr3",
            "dnsMode": self.dns_mode,
            "dnsPreset": self.dns_preset,
            "allowLan": true,
        }))
        .expect("static engine config")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_values_are_replaced_and_duplicates_dropped() {
        let e = |path: &str| Program { name: "x".into(), path: path.into() };
        let s = Settings {
            transport: "telepathy".into(),
            programs: vec![e(r"C:\A\Discord.exe"), e(r"D:\b\DISCORD.EXE"), e(r"C:\x.txt"), e(".exe")],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(s.transport, "auto");
        assert_eq!(s.programs.len(), 1);
        assert!(s.selected_files().contains("discord.exe"));
        assert!(Settings { only_selected: false, ..s }.selected_files().is_empty());
    }

    #[test]
    fn every_offered_choice_is_accepted_by_the_engine() {
        for mode in ["full_custom", "smart_ai", "standard"] {
            for preset in ["auto", "webshift", "malw", "dns_ai", "magicdns", "astracat", "nullsproxy", "geohide"] {
                for transport in ["auto", "http3", "http2"] {
                    let s = Settings {
                        transport: transport.into(),
                        dns_mode: mode.into(),
                        dns_preset: preset.into(),
                        ..Default::default()
                    };
                    assert_eq!(s.clone().sanitized(), s);
                    let config = s.engine_config();
                    // Выбранный вручную протокол не меняется ни на одном пути к серверу.
                    let picked = config.to_core_profile().unwrap().transport;
                    for route in 0..masquevpn::ROUTES.len() as u32 {
                        let mut config = s.engine_config();
                        config.route = route;
                        let profile = config.to_core_profile().unwrap();
                        assert!(transport == "auto" || profile.transport == picked);
                    }
                    config.to_smart_dns_config().unwrap();
                }
            }
        }
    }

    #[test]
    fn only_connection_settings_cause_a_reconnect() {
        let a = Settings::default();
        let b = Settings { autoconnect: true, only_selected: false, ..a.clone() };
        assert!(!a.needs_reconnect(&b));
        assert!(a.needs_reconnect(&Settings { transport: "http2".into(), ..a.clone() }));
    }
}
