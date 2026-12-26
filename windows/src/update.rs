//! Поиск новой версии в релизах KR4V3R на GitHub.

use serde::Serialize;
use serde_json::Value;

pub const RELEASES_PAGE: &str = "https://github.com/RazerDisa/KR4V3R-TG-Proxy2/releases";
pub const LATEST_API: &str = "https://api.github.com/repos/RazerDisa/KR4V3R-TG-Proxy2/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/RazerDisa/KR4V3R-TG-Proxy2/releases/download/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub notes: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let v = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(v)
}

/// Установщик новее текущей версии. Версия берётся из имени файла: в одном
/// релизе лежат и Android, и Windows, и номера у них могут различаться.
pub fn find(release: &Value, current: &str) -> Option<Update> {
    if release["draft"].as_bool() == Some(true) || release["prerelease"].as_bool() == Some(true) {
        return None;
    }
    release["assets"].as_array()?.iter().find_map(|asset| {
        let version = asset["name"].as_str()?.strip_prefix("KR4V3R-Windows-")?.strip_suffix("-Setup.exe")?;
        if numbers(version)? <= numbers(current)? {
            return None;
        }
        let url = asset["browser_download_url"].as_str()?;
        let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
        if !url.starts_with(DOWNLOAD_PREFIX) || sha256.len() != 64 {
            return None;
        }
        Some(Update {
            version: version.into(),
            url: url.into(),
            sha256,
            size: asset["size"].as_u64().unwrap_or(0),
            notes: release["body"].as_str().unwrap_or("").chars().take(4000).collect(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(name: &str, digest: Option<&str>) -> Value {
        json!({"tag_name": "v1.3.0", "body": "Новое", "assets": [
            {"name": "KR4V3R-1.1.2+4-arm64.apk", "browser_download_url": "x", "digest": "sha256:00"},
            {"name": name, "size": 5, "digest": digest,
             "browser_download_url": format!("{DOWNLOAD_PREFIX}v1.3.0/{name}")}]})
    }

    #[test]
    fn finds_only_a_newer_windows_installer_with_a_checksum() {
        let sum = format!("sha256:{}", "ab".repeat(32));
        let name = "KR4V3R-Windows-1.10.0-Setup.exe";
        let found = find(&release(name, Some(&sum)), "1.9.9").unwrap();
        assert_eq!((found.version.as_str(), found.size), ("1.10.0", 5));
        assert!(find(&release(name, Some(&sum)), "1.10.0").is_none());
        assert!(find(&release(name, None), "1.9.9").is_none());
        assert!(find(&json!({"assets": []}), "1.0.0").is_none());
        let mut foreign = release(name, Some(&sum));
        foreign["assets"][1]["browser_download_url"] = json!("https://evil.example/a.exe");
        assert!(find(&foreign, "1.0.0").is_none());
    }
}
