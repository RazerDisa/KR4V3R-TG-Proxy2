//! Какой программе принадлежит соединение.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::*;
use windows::core::PWSTR;

use crate::engine::bypass::FlowOwner;
use crate::engine::packet::{Flow, TCP};
use crate::settings::file_name;

#[derive(Default)]
pub struct Owner {
    selected: RwLock<HashSet<String>>,
    /// Номера процессов Windows использует повторно, поэтому помним недолго.
    names: Mutex<HashMap<u32, (String, Instant)>>,
}

impl Owner {
    pub fn set(&self, files: HashSet<String>) {
        *self.selected.write().unwrap() = files;
    }

    fn name(&self, pid: u32) -> String {
        let mut names = self.names.lock().unwrap();
        names.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(3));
        names
            .entry(pid)
            .or_insert_with(|| (file_name(&process_path(pid).unwrap_or_default()), Instant::now()))
            .0
            .clone()
    }
}

impl FlowOwner for Owner {
    fn splits(&self) -> bool {
        !self.selected.read().unwrap().is_empty()
    }

    fn is_direct(&self, flow: &Flow) -> bool {
        // Хозяин неизвестен — лучше в VPN, чем выдать настоящий адрес выбранной программы.
        let Some(pid) = owner_pid(flow) else { return false };
        let name = self.name(pid);
        !name.is_empty() && !self.selected.read().unwrap().contains(&name)
    }
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok().map(|_| String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

/// Таблица Windows: число строк, затем строки.
fn table(tcp: bool, ipv6: bool) -> Vec<u32> {
    let family = u32::from(if ipv6 { AF_INET6.0 } else { AF_INET.0 });
    let mut size = 64 * 1024u32;
    for _ in 0..5 {
        let mut buffer = vec![0u32; size as usize / 4 + 1];
        let ptr = Some(buffer.as_mut_ptr().cast());
        let code = unsafe {
            if tcp {
                GetExtendedTcpTable(ptr, &mut size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
            } else {
                GetExtendedUdpTable(ptr, &mut size, false, family, UDP_TABLE_OWNER_PID, 0)
            }
        };
        match code {
            0 => return buffer,
            122 => size += 16 * 1024,
            _ => break,
        }
    }
    vec![0]
}

unsafe fn rows<T>(table: &[u32]) -> &[T] {
    // Во всех этих таблицах поля 32-битные, строки начинаются сразу после счётчика.
    let count = (table[0] as usize).min((table.len() - 1) * 4 / size_of::<T>());
    unsafe { std::slice::from_raw_parts(table[1..].as_ptr().cast(), count) }
}

fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

fn owner_pid(flow: &Flow) -> Option<u32> {
    let (src, dst) = (flow.src, flow.dst);
    let v4 = |raw: u32| IpAddr::V4(Ipv4Addr::from(raw.to_ne_bytes()));
    let v6 = |raw: [u8; 16]| Ipv6Addr::from(raw).to_canonical();
    if flow.proto == TCP {
        if src.is_ipv4() {
            let table = table(true, false);
            let found = unsafe { rows::<MIB_TCPROW_OWNER_PID>(&table) }.iter().find(|r| {
                port(r.dwLocalPort) == src.port()
                    && port(r.dwRemotePort) == dst.port()
                    && v4(r.dwRemoteAddr) == dst.ip()
            });
            if let Some(row) = found {
                return Some(row.dwOwningPid);
            }
        }
        let table = table(true, true);
        return unsafe { rows::<MIB_TCP6ROW_OWNER_PID>(&table) }
            .iter()
            .find(|r| {
                port(r.dwLocalPort) == src.port()
                    && port(r.dwRemotePort) == dst.port()
                    && v6(r.ucRemoteAddr) == dst.ip()
            })
            .map(|r| r.dwOwningPid);
    }
    let fits = |ip: IpAddr| ip == src.ip() || ip.is_unspecified();
    if src.is_ipv4() {
        let table = table(false, false);
        let found = unsafe { rows::<MIB_UDPROW_OWNER_PID>(&table) }
            .iter()
            .find(|r| port(r.dwLocalPort) == src.port() && fits(v4(r.dwLocalAddr)));
        if let Some(row) = found {
            return Some(row.dwOwningPid);
        }
    }
    // Сокет «IPv6 и IPv4 сразу» виден только в этой таблице.
    let table = table(false, true);
    unsafe { rows::<MIB_UDP6ROW_OWNER_PID>(&table) }
        .iter()
        .find(|r| port(r.dwLocalPort) == src.port() && fits(v6(r.ucLocalAddr)))
        .map(|r| r.dwOwningPid)
}
