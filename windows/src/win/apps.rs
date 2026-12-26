//! Программы для списка исключений: запущенные и из меню «Пуск», со значками.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Serialize;
use windows::Win32::Foundation::{HWND, LPARAM, TRUE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, WIN32_FIND_DATAW};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PCWSTR};

use super::owner::process_path;
use super::{from_wide, wide};
use crate::settings::file_name;

#[derive(Serialize)]
pub struct App {
    pub name: String,
    pub path: String,
    pub running: bool,
    pub icon: Option<String>,
}

/// Части самой Windows, исключать которые бессмысленно.
const SYSTEM: [&str; 9] = [
    "kr4v3r.exe", "kr4v3r-service.exe", "explorer.exe", "applicationframehost.exe", "textinputhost.exe",
    "systemsettings.exe", "cmd.exe", "control.exe", "mmc.exe",
];

pub fn list() -> Vec<App> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let mut found: HashMap<String, App> = HashMap::new();
    for root in ["ProgramData", "APPDATA"] {
        if let Some(base) = std::env::var_os(root) {
            let menu = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs");
            walk(&menu, 0, &mut |link| {
                let name = link.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let low = name.to_lowercase();
                if low.contains("uninstall") || low.contains("удал") || low.contains("деинсталл") {
                    return;
                }
                if let Some(path) = target(link) {
                    add(&mut found, name, path, false);
                }
            });
        }
    }
    for path in windows() {
        let name = Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        add(&mut found, name, path, true);
    }
    let mut apps: Vec<_> = found.into_values().collect();
    for app in &mut apps {
        app.icon = icon(&app.path);
    }
    apps.sort_by_key(|a| (!a.running, a.name.to_lowercase()));
    if com {
        unsafe { CoUninitialize() };
    }
    apps
}

fn add(found: &mut HashMap<String, App>, name: String, path: String, running: bool) {
    let file = file_name(&path);
    if !file.ends_with(".exe") || SYSTEM.contains(&file.as_str()) {
        return;
    }
    let app = found.entry(file).or_insert(App { name, path, running, icon: None });
    app.running |= running;
}

fn walk(dir: &Path, depth: u8, each: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 4 {
                walk(&path, depth + 1, each);
            }
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            each(&path);
        }
    }
}

fn target(link: &Path) -> Option<String> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell.cast::<IPersistFile>().ok()?.Load(PCWSTR(wide(&link.to_string_lossy()).as_ptr()), STGM_READ).ok()?;
        let mut path = [0u16; 1024];
        shell.GetPath(&mut path, &mut WIN32_FIND_DATAW::default(), 0).ok()?;
        let path = from_wide(&path);
        if path.is_empty() || !Path::new(&path).exists() {
            return None;
        }
        // Discord и похожие запускаются через Update.exe --processStart Имя.exe
        let mut args = [0u16; 1024];
        let _ = shell.GetArguments(&mut args);
        let args = from_wide(&args);
        if let Some(rest) = args.split("--processStart").nth(1) {
            let exe = rest.trim_start_matches([' ', '=']).trim_start_matches('"');
            let exe = exe.split(['"', ' ']).next().unwrap_or_default();
            if exe.to_lowercase().ends_with(".exe") {
                let dir = Path::new(&path).parent()?;
                let inner = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path().join(exe)).find(|p| p.exists());
                return Some(inner.unwrap_or_else(|| dir.join(exe)).to_string_lossy().into_owned());
            }
        }
        Some(path)
    }
}

/// Программы, у которых сейчас есть окно.
fn windows() -> Vec<String> {
    unsafe extern "system" fn visit(window: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                (*(out.0 as *mut Vec<u32>)).push(pid);
            }
        }
        TRUE
    }
    let mut pids: Vec<u32> = Vec::new();
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut pids as isize)) };
    pids.sort_unstable();
    pids.dedup();
    pids.into_iter().filter_map(process_path).collect()
}

/// Значок программы картинкой, которую понимает страница окна.
pub fn icon(path: &str) -> Option<String> {
    unsafe {
        let mut info = SHFILEINFOW::default();
        let size = size_of::<SHFILEINFOW>() as u32;
        SHGetFileInfoW(
            PCWSTR(wide(path).as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if info.hIcon.is_invalid() {
            return None;
        }
        let png = render(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png?)))
    }
}

unsafe fn render(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut parts = ICONINFO::default();
        GetIconInfo(icon, &mut parts).ok()?;
        let mut bitmap = BITMAP::default();
        GetObjectW(parts.hbmColor.into(), size_of::<BITMAP>() as i32, Some((&raw mut bitmap).cast()));
        let (w, h) = (bitmap.bmWidth, bitmap.bmHeight);
        let mut pixels = vec![0u8; (w.max(0) * h.max(0) * 4) as usize];
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let lines = if pixels.is_empty() {
            0
        } else {
            GetDIBits(dc, parts.hbmColor, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS)
        };
        ReleaseDC(None, dc);
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        if lines == 0 {
            return None;
        }
        // У старых значков прозрачности нет, и все пиксели выглядят невидимыми.
        let opaque = pixels.chunks_exact(4).all(|p| p[3] == 0);
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            if opaque {
                p[3] = 255;
            }
        }
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(&pixels).ok()?;
        Some(out)
    }
}
