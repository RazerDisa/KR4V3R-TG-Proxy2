//! Установка и удаление службы, права на папку с ключами.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, SetFileSecurityW,
};
use windows::core::PCWSTR;
use windows_service::service::*;
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

use super::wide;

pub const SERVICE: &str = "KR4V3RVPN";

pub struct Descriptor(pub PSECURITY_DESCRIPTOR);

impl Descriptor {
    pub fn parse(sddl: &str) -> Result<Self, String> {
        let mut out = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide(sddl).as_ptr()),
                SDDL_REVISION_1,
                &mut out,
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        Ok(Self(out))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// Папка с ключом WARP и настройками: доступ только у системы и администраторов.
pub fn data_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let dir = PathBuf::from(base).join("KR4V3R");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let rights = Descriptor::parse("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")?;
    let path = wide(&dir.to_string_lossy());
    unsafe {
        SetFileSecurityW(
            PCWSTR(path.as_ptr()),
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            rights.0,
        )
    }
    .ok()
    .map_err(|e| format!("права на папку данных: {e}"))?;
    Ok(dir)
}

fn text(e: windows_service::Error) -> String {
    match e {
        windows_service::Error::Winapi(e) => e.to_string(),
        e => e.to_string(),
    }
}

pub fn install() -> Result<(), String> {
    let access = ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE;
    let manager = ServiceManager::local_computer(None::<&str>, access).map_err(text)?;
    let info = ServiceInfo {
        name: SERVICE.into(),
        display_name: "KR4V3R VPN".into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: super::install_dir().join("kr4v3r-service.exe"),
        launch_arguments: vec![OsString::from("service")],
        dependencies: vec![],
        account_name: None,
        account_password: None,
    };
    let service = match manager.open_service(SERVICE, ServiceAccess::ALL_ACCESS) {
        Ok(service) => {
            service.change_config(&info).map_err(text)?;
            service
        }
        Err(_) => manager.create_service(&info, ServiceAccess::ALL_ACCESS).map_err(text)?,
    };
    let _ = service.set_description("Держит VPN-подключение KR4V3R");
    let restart = |secs| ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(secs) };
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(3600)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![restart(1), restart(5), restart(30)]),
        })
        .map_err(text)?;
    start()
}

pub fn start() -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(text)?;
    let service = manager
        .open_service(SERVICE, ServiceAccess::START | ServiceAccess::QUERY_STATUS)
        .map_err(text)?;
    if service.query_status().map_err(text)?.current_state != ServiceState::Running {
        service.start::<&str>(&[]).map_err(text)?;
    }
    Ok(())
}

/// Останавливает службу и ждёт, пока Windows освободит её файлы.
pub fn stop(delete: bool) -> Result<(), String> {
    let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(text)?;
    let access = ServiceAccess::STOP | ServiceAccess::QUERY_STATUS | ServiceAccess::DELETE;
    let Ok(service) = manager.open_service(SERVICE, access) else { return Ok(()) };
    let _ = service.stop();
    let deadline = Instant::now() + Duration::from_secs(20);
    while service.query_status().map_err(text)?.current_state != ServiceState::Stopped {
        if Instant::now() > deadline {
            return Err("служба не остановилась".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if delete { service.delete().map_err(text) } else { Ok(()) }
}
