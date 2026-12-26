//! Windows спрашивает DNS через все сети сразу. Пока VPN включён, закрываем
//! порт 53 везде, кроме адаптера VPN, иначе запросы увидит провайдер.
//!
//! Правила живут в динамическом сеансе: если служба упадёт, Windows уберёт их сама.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WindowsFilteringPlatform::*;
use windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT;
use windows::core::{GUID, PCWSTR, PWSTR};

use super::wide;

const SUBLAYER: GUID = GUID::from_u128(0x4b523456_3352_4d5e_9a11_5d0c7e1f2a01);

pub struct DnsGuard(HANDLE);

// Дескриптор WFP можно закрывать из любого потока.
unsafe impl Send for DnsGuard {}

impl Drop for DnsGuard {
    fn drop(&mut self) {
        unsafe { FwpmEngineClose0(self.0) };
    }
}

fn check(code: u32) -> Result<(), String> {
    if code == 0 { Ok(()) } else { Err(format!("защита DNS: ошибка Windows 0x{code:08x}")) }
}

fn condition(field: GUID, kind: FWP_DATA_TYPE, value: FWP_CONDITION_VALUE0_0) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        fieldKey: field,
        matchType: FWP_MATCH_EQUAL,
        conditionValue: FWP_CONDITION_VALUE0 { r#type: kind, Anonymous: value },
    }
}

impl DnsGuard {
    pub fn new(tun_luid: u64) -> Result<Self, String> {
        let mut name = wide("KR4V3R DNS");
        let title = FWPM_DISPLAY_DATA0 { name: PWSTR(name.as_mut_ptr()), description: PWSTR::null() };
        unsafe {
            let session = FWPM_SESSION0 {
                displayData: title,
                flags: FWPM_SESSION_FLAG_DYNAMIC,
                ..Default::default()
            };
            let mut engine = HANDLE::default();
            check(FwpmEngineOpen0(PCWSTR::null(), RPC_C_AUTHN_WINNT, None, Some(&session), &mut engine))?;
            let guard = Self(engine);
            let sublayer = FWPM_SUBLAYER0 {
                subLayerKey: SUBLAYER,
                displayData: title,
                weight: u16::MAX,
                ..Default::default()
            };
            check(FwpmSubLayerAdd0(engine, &sublayer, None))?;

            let me = std::env::current_exe().map_err(|e| e.to_string())?;
            let me = wide(&me.to_string_lossy());
            let mut app: *mut FWP_BYTE_BLOB = std::ptr::null_mut();
            check(FwpmGetAppIdFromFileName0(PCWSTR(me.as_ptr()), &mut app))?;
            let mut luid = tun_luid;
            let port = || condition(FWPM_CONDITION_IP_REMOTE_PORT, FWP_UINT16, FWP_CONDITION_VALUE0_0 { uint16: 53 });
            let mut added = Ok(());
            for layer in [FWPM_LAYER_ALE_AUTH_CONNECT_V4, FWPM_LAYER_ALE_AUTH_CONNECT_V6] {
                let loopback = FWPM_FILTER_CONDITION0 {
                    matchType: FWP_MATCH_FLAGS_ALL_SET,
                    ..condition(
                        FWPM_CONDITION_FLAGS,
                        FWP_UINT32,
                        FWP_CONDITION_VALUE0_0 { uint32: FWP_CONDITION_FLAG_IS_LOOPBACK },
                    )
                };
                let rules = [
                    (15, FWP_ACTION_PERMIT, vec![port(), condition(FWPM_CONDITION_ALE_APP_ID, FWP_BYTE_BLOB_TYPE, FWP_CONDITION_VALUE0_0 { byteBlob: app })]),
                    (14, FWP_ACTION_PERMIT, vec![port(), condition(FWPM_CONDITION_IP_LOCAL_INTERFACE, FWP_UINT64, FWP_CONDITION_VALUE0_0 { uint64: &mut luid })]),
                    (13, FWP_ACTION_PERMIT, vec![port(), loopback]),
                    (1, FWP_ACTION_BLOCK, vec![port()]),
                ];
                for (weight, action, mut conditions) in rules {
                    let filter = FWPM_FILTER0 {
                        displayData: title,
                        layerKey: layer,
                        subLayerKey: SUBLAYER,
                        weight: FWP_VALUE0 { r#type: FWP_UINT8, Anonymous: FWP_VALUE0_0 { uint8: weight } },
                        numFilterConditions: conditions.len() as u32,
                        filterCondition: conditions.as_mut_ptr(),
                        action: FWPM_ACTION0 { r#type: action, ..Default::default() },
                        ..Default::default()
                    };
                    added = added.and(check(FwpmFilterAdd0(engine, &filter, None, None)));
                }
            }
            FwpmFreeMemory0((&raw mut app).cast());
            added.map(|_| guard)
        }
    }
}
