//! Разговор окна со службой: по одной строке JSON на запрос и на ответ.

use serde::{Deserialize, Serialize};

use crate::health::Phase;
use crate::settings::Settings;

pub const PIPE: &str = r"\\.\pipe\kr4v3r-vpn";
pub const MAX_LINE: usize = 1 << 20;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Status,
    Connect,
    Disconnect,
    GetSettings,
    SetSettings { settings: Settings },
    Logs,
    ResetIdentity,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    /// Что хочет пользователь; `phase` — что есть на самом деле.
    pub wanted: bool,
    pub phase: Phase,
    pub since_ms: Option<u64>,
    pub tx: u64,
    pub rx: u64,
    pub rtt_ms: Option<u32>,
    pub transport: Option<String>,
    pub dns: Option<String>,
    pub error: Option<String>,
    pub reconnects: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Response {
    Ok,
    Status { status: Status },
    Settings { settings: Settings },
    Logs { lines: Vec<String> },
    Error { message: String },
}
