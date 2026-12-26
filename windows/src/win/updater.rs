//! Скачивание новой версии. Устанавливается только файл с той же контрольной
//! суммой, которую сообщил GitHub.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::update::{LATEST_API, Update, find};

const MAX_SIZE: u64 = 300 << 20;

fn folder() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("нет папки пользователя")?;
    Ok(PathBuf::from(base).join("KR4V3R"))
}

/// Метка «после обновления включить VPN снова».
pub fn reconnect_marker() -> Option<PathBuf> {
    folder().ok().map(|dir| dir.join("reconnect"))
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("KR4V3R-Windows/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())
}

pub async fn check() -> Result<Option<Update>, String> {
    let failed = |e: reqwest::Error| format!("Не удалось проверить обновления: {}", e.without_url());
    let response = client()?
        .get(LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(failed)?;
    // Релизов ещё нет.
    if response.status().as_u16() == 404 {
        return Ok(None);
    }
    let release: Value = response.error_for_status().map_err(failed)?.json().await.map_err(failed)?;
    Ok(find(&release, env!("CARGO_PKG_VERSION")))
}

pub async fn download(update: &Update, progress: impl Fn(f64)) -> Result<PathBuf, String> {
    let failed = |e: reqwest::Error| format!("Скачивание прервалось: {}", e.without_url());
    let disk = |e: std::io::Error| format!("Не удалось сохранить обновление: {e}");
    let dir = folder()?.join("updates");
    // Старые установщики больше не нужны.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(disk)?;
    let mut response = client()?.get(&update.url).send().await.and_then(|r| r.error_for_status()).map_err(failed)?;
    let total = response.content_length().unwrap_or(update.size).max(1);
    let path = dir.join(format!("KR4V3R-Windows-{}-Setup.exe", update.version));
    let mut file = std::fs::File::create(&path).map_err(disk)?;
    let (mut hash, mut done, mut shown) = (Sha256::new(), 0u64, 0u64);
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        done += chunk.len() as u64;
        if done > MAX_SIZE {
            return Err("Файл обновления слишком большой".into());
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(disk)?;
        if done * 100 / total != shown {
            shown = done * 100 / total;
            progress((done as f64 / total as f64).min(1.0));
        }
    }
    file.sync_all().map_err(disk)?;
    drop(file);
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != update.sha256 {
        let _ = std::fs::remove_file(&path);
        return Err("Файл обновления повреждён, попробуйте ещё раз".into());
    }
    Ok(path)
}
