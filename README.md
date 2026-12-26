# KR4V3R TG Proxy

Личное Android-приложение: локальный прокси для Telegram (MTProto и SOCKS5) и режим VPN через Cloudflare WARP. Android 8.0+.

## Сборка

Нужны JDK 17 и Android SDK 36.

1. Скопировать `keystore.properties.example` в `keystore.properties` и указать свой ключ подписи. Сам ключ и этот файл в репозиторий не попадают.
2. Собрать:

   ```
   ./gradlew :app:assembleRelease -PsingleAbi=arm64-v8a
   ```

3. Готовый файл появится в `app/build/outputs/apk/release/`.

Обновление ставится поверх старой версии, только если подписано тем же ключом.

## Релиз

При выпуске релиза на GitHub (**Releases → Draft a new release**, ветка `kr4v3r`) APK собирается и прикладывается к нему сам: `.github/workflows/release.yml`. Перед этим нужно поднять `versionCode` и `versionName` в `app/build.gradle.kts`.

Приложение само находит новый релиз и предлагает скачать APK. Имя файла вида `KR4V3R-1.1.2+4-arm64.apk` менять нельзя: из него берётся версия.

Один раз нужны секреты в **Settings → Secrets and variables → Actions**:

- `RELEASE_KEYSTORE_BASE64`: файл ключа в base64
- `RELEASE_KEYSTORE_PASSWORD`: пароль ключа

## Windows

Папка `windows/`: VPN через Cloudflare WARP для Windows 10 и 11 (64 бита) для всех программ или только для выбранных.

- `kr4v3r-service.exe` — служба, держит подключение. Работает с правами системы.
- `KR4V3R.exe` — окно и значок возле часов, прав администратора не требует.

Сборку, установку и проверку VPN на настоящей Windows делает `.github/workflows/windows.yml`. При выпуске релиза установщик `KR4V3R-Windows-<версия>-Setup.exe` прикладывается к нему сам, если проверка прошла. Имя файла менять нельзя: по нему программа находит обновление. Номер версии задаётся в `windows/Cargo.toml` и может отличаться от версии для Android.

## Где что менять

- Название и ссылки: `app/src/main/java/com/mirrly/tgproxy/Brand.kt`
- Цвета: `app/src/main/java/com/mirrly/tgproxy/ui/theme/`
- Кнопка-затмение и логотип: `app/src/main/java/com/mirrly/tgproxy/ui/kraver/KraverUi.kt`
- Номер версии: `app/build.gradle.kts`

## Происхождение и лицензия

Данный продукт является сторонним форком на основе исходного кода Mirrly TG Proxy. Оригинальный проект: R1Xern (Mirrly Dev).

https://github.com/MirrlyDev/Mirrly-TG-Proxy

Лицензия GPLv3 (`LICENSE`), дополнительные условия автора в `TERMS_OF_USE.md`.
