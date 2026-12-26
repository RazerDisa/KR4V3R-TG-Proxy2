//! Окно KR4V3R и значок возле часов. Работает с правами обычного пользователя,
//! всё, что касается сети, делает служба.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod app {
    use std::borrow::Cow;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use kr4v3r::health::Phase;
    use kr4v3r::ipc::{Request, Response, Status};
    use kr4v3r::settings::{Settings, file_name};
    use kr4v3r::update::{RELEASES_PAGE, Update};
    use kr4v3r::win::{apps, pipe, shell, updater};
    use serde_json::{Value, json};
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
    use tao::window::{Icon, Theme, WindowBuilder};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
    use windows::core::w;
    use wry::http::Response as Page;
    use wry::{NewWindowResponse, WebContext, WebViewBuilder};

    const SOURCE: &str = "https://github.com/RazerDisa/KR4V3R-TG-Proxy2/tree/windows";
    const HOME: &str = "http://kr.localhost/";

    enum Note {
        Show,
        Quit,
        Script(String),
        Status(Option<Status>),
    }

    struct Shared {
        proxy: Mutex<EventLoopProxy<Note>>,
        update: Mutex<Option<Update>>,
        runtime: tokio::runtime::Runtime,
    }

    impl Shared {
        fn send(&self, note: Note) {
            let _ = self.proxy.lock().unwrap().send_event(note);
        }

        fn push(&self, kind: &str, value: impl serde::Serialize) {
            self.send(Note::Script(format!("kr.push({},{})", script(&kind), script(&value))));
        }

        fn check_update(&self) -> Result<Option<Update>, String> {
            let found = self.runtime.block_on(updater::check())?;
            *self.update.lock().unwrap() = found.clone();
            Ok(found)
        }

        fn install_update(&self) -> Result<(), String> {
            let update = self.update.lock().unwrap().clone().ok_or("Обновление не найдено")?;
            let file = self.runtime.block_on(updater::download(&update, |part| self.push("progress", part)))?;
            let active = status().is_some_and(|s| s.wanted);
            let marker = updater::reconnect_marker();
            if let (true, Some(marker)) = (active, &marker) {
                let _ = std::fs::write(marker, b"");
            }
            let started = shell::open(&file.to_string_lossy(), "/S", true);
            match &started {
                Ok(()) => self.send(Note::Quit),
                Err(_) => {
                    if let Some(marker) = marker {
                        let _ = std::fs::remove_file(marker);
                    }
                }
            }
            started
        }
    }

    /// JSON, который безопасно вставить в текст скрипта.
    fn script(value: &impl serde::Serialize) -> String {
        serde_json::to_string(value)
            .unwrap_or_else(|_| "null".into())
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029")
    }

    fn status() -> Option<Status> {
        match pipe::ask(&Request::Status) {
            Ok(Response::Status { status }) => Some(status),
            _ => None,
        }
    }

    fn ask(request: Request) -> Result<Value, String> {
        match pipe::ask(&request).map_err(|e| format!("Служба не отвечает: {e}"))? {
            Response::Ok => Ok(Value::Null),
            Response::Settings { settings } => serde_json::to_value(settings).map_err(|e| e.to_string()),
            Response::Logs { lines } => Ok(json!(lines)),
            Response::Status { status } => serde_json::to_value(status).map_err(|e| e.to_string()),
            Response::Error { message } => Err(message),
        }
    }

    fn handle(shared: &Shared, message: &Value) -> Result<Value, String> {
        let text = |key: &str| message[key].as_str().unwrap_or_default();
        Ok(match text("cmd") {
            "ready" => json!({
                "version": env!("CARGO_PKG_VERSION"),
                "autostart": shell::autostart(),
                "status": status(),
            }),
            "connect" => ask(Request::Connect)?,
            "disconnect" => ask(Request::Disconnect)?,
            "get_settings" => ask(Request::GetSettings)?,
            "set_settings" => {
                let settings: Settings =
                    serde_json::from_value(message["settings"].clone()).map_err(|e| e.to_string())?;
                ask(Request::SetSettings { settings })?
            }
            "logs" => ask(Request::Logs)?,
            "reset_identity" => ask(Request::ResetIdentity)?,
            "start_service" => {
                shell::start_service()?;
                Value::Null
            }
            "set_autostart" => {
                shell::set_autostart(message["on"].as_bool().unwrap_or(false))?;
                Value::Null
            }
            "apps" => json!(apps::list()),
            "icons" => {
                let paths = message["paths"].as_array().cloned().unwrap_or_default();
                let icons = paths.iter().filter_map(|p| p.as_str());
                Value::Object(icons.filter_map(|p| Some((file_name(p), json!(apps::icon(p)?)))).collect())
            }
            "pick_exe" => {
                let picked = rfd::FileDialog::new()
                    .set_title("Программа, которая пойдёт мимо VPN")
                    .add_filter("Программы", &["exe"])
                    .pick_file();
                match picked {
                    Some(path) => json!({
                        "name": path.file_stem().unwrap_or_default().to_string_lossy(),
                        "path": path.to_string_lossy(),
                        "icon": apps::icon(&path.to_string_lossy()),
                    }),
                    None => Value::Null,
                }
            }
            "check_update" => json!(shared.check_update()?),
            "install_update" => {
                shared.install_update()?;
                Value::Null
            }
            "open" => {
                shell::open(if text("what") == "source" { SOURCE } else { RELEASES_PAGE }, "", false)?;
                Value::Null
            }
            "copy" => {
                shell::copy(text("text"))?;
                Value::Null
            }
            other => return Err(format!("неизвестная команда {other}")),
        })
    }

    fn page(path: &str) -> Page<Cow<'static, [u8]>> {
        let (kind, body): (_, &'static [u8]) = match path {
            "/" => ("text/html; charset=utf-8", include_bytes!("../ui/index.html")),
            "/eclipse.webp" => ("image/webp", include_bytes!("../ui/eclipse.webp")),
            _ => return Page::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap(),
        };
        Page::builder().header("Content-Type", kind).body(Cow::Borrowed(body)).unwrap()
    }

    fn tray_image(on: bool) -> tray_icon::Icon {
        let raw: &[u8] = if on { include_bytes!("../ui/tray-on.png") } else { include_bytes!("../ui/tray-off.png") };
        let mut reader = png::Decoder::new(raw).read_info().expect("tray icon");
        let mut pixels = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels).expect("tray icon");
        tray_icon::Icon::from_rgba(pixels, info.width, info.height).expect("tray icon")
    }

    fn describe(status: &Option<Status>) -> &'static str {
        match status {
            None => "служба не запущена",
            Some(s) => match s.phase {
                Phase::On => "VPN включён",
                Phase::Off if !s.wanted => "VPN выключен",
                Phase::NoNetwork => "нет интернета",
                Phase::Broken => "связь пропала, переподключение",
                _ => "подключение",
            },
        }
    }

    pub fn main() {
        // Вторая копия только показывает окно первой.
        let show = unsafe { CreateEventW(None, false, false, w!(r"Local\KR4V3R-show")) };
        let second = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let Ok(show) = show else { return };
        if second {
            let _ = unsafe { SetEvent(show) };
            return;
        }
        if let Err(error) = open(show) {
            shell::fatal(&error);
        }
    }

    fn open(show: windows::Win32::Foundation::HANDLE) -> Result<(), String> {
        let hidden = std::env::args().any(|a| a == "--tray");
        let events = EventLoopBuilder::<Note>::with_user_event().build();
        let shared = Arc::new(Shared {
            proxy: Mutex::new(events.create_proxy()),
            update: Mutex::new(None),
            runtime: tokio::runtime::Runtime::new().map_err(|e| e.to_string())?,
        });

        let icon = |size| Icon::from_resource(1, Some(tao::dpi::PhysicalSize::new(size, size))).ok();
        let window = WindowBuilder::new()
            .with_title("KR4V3R")
            .with_inner_size(LogicalSize::new(920.0, 640.0))
            .with_min_inner_size(LogicalSize::new(780.0, 560.0))
            .with_theme(Some(Theme::Dark))
            .with_background_color((0, 0, 0, 255))
            .with_window_icon(icon(32))
            .with_taskbar_icon(icon(64))
            .with_visible(false)
            .build(&events)
            .map_err(|e| e.to_string())?;

        let data = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join(r"KR4V3R\webview"));
        let mut context = WebContext::new(data);
        let from_page = Arc::clone(&shared);
        let webview = WebViewBuilder::new_with_web_context(&mut context)
            .with_background_color((0, 0, 0, 255))
            .with_devtools(false)
            .with_custom_protocol("kr".into(), |_, request| page(request.uri().path()))
            .with_navigation_handler(|url| url.starts_with(HOME))
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                let shared = Arc::clone(&from_page);
                let Ok(message) = serde_json::from_str::<Value>(request.body()) else { return };
                std::thread::spawn(move || {
                    let id = message["id"].as_u64().unwrap_or(0);
                    let (error, value) = match handle(&shared, &message) {
                        Ok(value) => (None, value),
                        Err(error) => (Some(error), Value::Null),
                    };
                    shared.send(Note::Script(format!("kr.reply({id},{},{})", script(&error), script(&value))));
                });
            })
            .with_url(HOME)
            .build(&window)
            .map_err(|e| format!("Не удалось открыть окно. Установите Microsoft Edge WebView2 Runtime.\n\n{e}"))?;

        let item_open = MenuItem::new("Открыть KR4V3R", true, None);
        let item_vpn = MenuItem::new("Включить VPN", false, None);
        let item_quit = MenuItem::new("Выключить VPN и выйти", true, None);
        let menu = Menu::new();
        menu.append_items(&[&item_open, &item_vpn, &PredefinedMenuItem::separator(), &item_quit])
            .map_err(|e| e.to_string())?;
        let (image_on, image_off) = (tray_image(true), tray_image(false));
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(image_off.clone())
            .with_tooltip("KR4V3R")
            .build()
            .map_err(|e| e.to_string())?;

        let wanted = Arc::new(Mutex::new(false));
        let ids = (item_open.id().clone(), item_vpn.id().clone(), item_quit.id().clone());
        let (from_menu, menu_wanted) = (Arc::clone(&shared), Arc::clone(&wanted));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id == ids.0 {
                from_menu.send(Note::Show);
            } else if event.id == ids.1 {
                let on = !*menu_wanted.lock().unwrap();
                std::thread::spawn(move || ask(if on { Request::Connect } else { Request::Disconnect }));
            } else if event.id == ids.2 {
                let shared = Arc::clone(&from_menu);
                std::thread::spawn(move || {
                    let _ = ask(Request::Disconnect);
                    shared.send(Note::Quit);
                });
            }
        }));
        let from_tray = Arc::clone(&shared);
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                from_tray.send(Note::Show);
            }
        }));

        // Дескриптор Windows — просто число, его можно отдать другому потоку.
        let show = show.0 as usize;
        let waiter = Arc::clone(&shared);
        std::thread::spawn(move || {
            let show = windows::Win32::Foundation::HANDLE(show as *mut _);
            while unsafe { WaitForSingleObject(show, INFINITE) }.0 == 0 {
                waiter.send(Note::Show);
            }
        });
        let poll = Arc::clone(&shared);
        std::thread::spawn(move || {
            // Обновление прервало работающий VPN: включаем его обратно.
            if let Some(marker) = updater::reconnect_marker()
                && std::fs::remove_file(marker).is_ok()
            {
                for _ in 0..30 {
                    if ask(Request::Connect).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            loop {
                poll.send(Note::Status(status()));
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        let updates = Arc::clone(&shared);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            loop {
                let checked = updates.check_update();
                if let Ok(Some(update)) = &checked {
                    updates.push("update", update);
                }
                std::thread::sleep(Duration::from_secs(if checked.is_ok() { 24 * 3600 } else { 1800 }));
            }
        });

        if !hidden {
            window.set_visible(true);
        }
        let mut shown = String::new();
        let mut last_on = false;
        events.run(move |event, _, flow| {
            *flow = ControlFlow::Wait;
            match event {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => window.set_visible(false),
                Event::UserEvent(Note::Show) => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
                Event::UserEvent(Note::Quit) => *flow = ControlFlow::Exit,
                Event::UserEvent(Note::Script(code)) => {
                    let _ = webview.evaluate_script(&code);
                }
                Event::UserEvent(Note::Status(status)) => {
                    *wanted.lock().unwrap() = status.as_ref().is_some_and(|s| s.wanted);
                    let on = status.as_ref().is_some_and(|s| s.phase == Phase::On);
                    let text = format!("KR4V3R: {}", describe(&status));
                    if text != shown {
                        let _ = tray.set_tooltip(Some(&text));
                        shown = text;
                    }
                    if on != last_on {
                        let _ = tray.set_icon(Some(if on { image_on.clone() } else { image_off.clone() }));
                        last_on = on;
                    }
                    item_vpn.set_enabled(status.is_some());
                    item_vpn.set_text(if *wanted.lock().unwrap() { "Выключить VPN" } else { "Включить VPN" });
                    // Скрытому окну обновления не нужны, но при показе оно должно быть свежим.
                    let _ = webview.evaluate_script(&format!("kr.push('status',{})", script(&status)));
                }
                _ => {}
            }
        })
    }
}

#[cfg(windows)]
fn main() {
    app::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Эта программа работает только в Windows");
}
