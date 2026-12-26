//! Мелочи оболочки: автозапуск, запуск с правами администратора, буфер обмена.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{PCWSTR, w};

use super::wide;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("KR4V3R"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let code = unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let command = wide(&format!("\"{}\" --tray", exe.display()));
            let bytes = (command.len() * 2) as u32;
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("KR4V3R"), REG_SZ.0, Some(command.as_ptr().cast()), bytes)
        } else if autostart() {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("KR4V3R"))
        } else {
            ERROR_SUCCESS
        }
    };
    if code == ERROR_SUCCESS { Ok(()) } else { Err(format!("автозапуск: ошибка Windows {}", code.0)) }
}

/// `admin` показывает окно подтверждения Windows. Ошибка, если человек отказался.
pub fn open(what: &str, args: &str, admin: bool) -> Result<(), String> {
    let (what, args) = (wide(what), wide(args));
    let verb = if admin { w!("runas") } else { w!("open") };
    let code = unsafe {
        ShellExecuteW(None, verb, PCWSTR(what.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL)
    }
    .0 as usize;
    match code {
        33.. => Ok(()),
        5 => Err("Без разрешения Windows это не сделать".into()),
        _ => Err(format!("Не удалось запустить, ошибка Windows {code}")),
    }
}

pub fn start_service() -> Result<(), String> {
    let service = super::install_dir().join("kr4v3r-service.exe");
    if !Path::new(&service).exists() {
        return Err("Файл службы не найден, переустановите KR4V3R".into());
    }
    open(&service.to_string_lossy(), "start", true)
}

pub fn copy(text: &str) -> Result<(), String> {
    const CF_UNICODETEXT: u32 = 13;
    let text = wide(&text.replace('\n', "\r\n"));
    unsafe {
        OpenClipboard(None).map_err(|e| e.to_string())?;
        let result = (|| {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
            std::ptr::copy_nonoverlapping(text.as_ptr(), GlobalLock(memory).cast(), text.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(memory.0))).map(|_| ())
        })();
        let _ = CloseClipboard();
        result.map_err(|e: windows::core::Error| e.to_string())
    }
}

pub fn fatal(message: &str) {
    unsafe { MessageBoxW(None, PCWSTR(wide(message).as_ptr()), w!("KR4V3R"), MB_ICONERROR) };
}
