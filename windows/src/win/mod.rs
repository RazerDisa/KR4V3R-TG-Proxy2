//! Всё, что умеет только Windows.

pub mod apps;
pub mod controller;
pub mod dns_guard;
pub mod net;
pub mod owner;
pub mod pipe;
pub mod protector;
pub mod setup;
pub mod shell;
pub mod tun;
pub mod updater;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or(&[]))
}

/// Папка установки: рядом с программой лежат служба и wintun.dll.
pub fn install_dir() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Into::into))
        .unwrap_or_default()
}
