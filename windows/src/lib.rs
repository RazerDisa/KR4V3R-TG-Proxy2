//! KR4V3R для Windows. Лицензия GPL-3.0-or-later.
//!
//! `engine`, `health`, `settings`, `ipc` не зависят от Windows и проверяются тестами на любой системе.

pub mod engine;
pub mod health;
pub mod ipc;
pub mod log;
pub mod settings;
pub mod update;
#[cfg(windows)]
pub mod win;
