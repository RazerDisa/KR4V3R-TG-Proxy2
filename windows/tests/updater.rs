//! Настоящее скачивание с GitHub. Нужна сеть, поэтому запускается отдельно: `-- --ignored`.
#![cfg(windows)]

use kr4v3r::update::Update;
use kr4v3r::win::updater::{check, download};

#[tokio::test]
#[ignore]
async fn release_file_is_downloaded_and_verified() {
    let mut update = Update {
        version: "0.0.1".into(),
        url: "https://github.com/RazerDisa/KR4V3R-TG-Proxy2/releases/download/v1.1.2/KR4V3R-1.1.2%2B4-arm64.apk".into(),
        sha256: "11f0540604222affb734a86e3bc8225f1a18e018e2edabf7e2d7c73bbbf840f9".into(),
        size: 31_226_101,
        notes: String::new(),
    };
    let last = std::cell::Cell::new(0.0);
    let file = download(&update, |part| last.set(part)).await.unwrap();
    assert_eq!(std::fs::metadata(&file).unwrap().len(), update.size);
    assert_eq!(last.get(), 1.0);

    update.sha256 = "00".repeat(32);
    assert!(download(&update, |_| ()).await.is_err());
    assert!(!file.exists(), "a damaged file must not stay on disk");

    // GitHub может ограничить частоту запросов, но ответ обязан быть понятным.
    if let Err(error) = check().await {
        assert!(error.contains("обновления"), "{error}");
    }
}
