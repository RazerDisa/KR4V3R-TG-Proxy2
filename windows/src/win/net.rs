//! Маршруты и адреса: где настоящая сеть и как направить трафик в адаптер VPN.
//! Всё настраивается на самом адаптере, поэтому исчезает вместе с ним.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::Command;

use windows::Win32::Foundation::{ERROR_OBJECT_ALREADY_EXISTS, WIN32_ERROR};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NET_LUID_LH};
use windows::Win32::Networking::WinSock::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Physical {
    /// Номера сетевых адаптеров, через которые идёт обычный интернет.
    pub v4: Option<u32>,
    pub v6: Option<u32>,
    /// Адреса этих адаптеров: по ним видно, что сеть сменилась.
    pub addresses: Vec<IpAddr>,
    pub dns: Vec<SocketAddr>,
}

impl Physical {
    pub fn online(&self) -> bool {
        self.v4.is_some() || self.v6.is_some()
    }
}

fn check(code: WIN32_ERROR, what: &str) -> Result<(), String> {
    if code.0 == 0 { Ok(()) } else { Err(format!("{what}: ошибка Windows {}", code.0)) }
}

unsafe fn sockaddr(ptr: *const SOCKADDR) -> Option<SocketAddr> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        match (*ptr).sa_family {
            AF_INET => {
                let a = &*ptr.cast::<SOCKADDR_IN>();
                Some((Ipv4Addr::from(u32::from_be(a.sin_addr.S_un.S_addr)), u16::from_be(a.sin_port)).into())
            }
            AF_INET6 => {
                let a = &*ptr.cast::<SOCKADDR_IN6>();
                Some((Ipv6Addr::from(a.sin6_addr.u.Byte), u16::from_be(a.sin6_port)).into())
            }
            _ => None,
        }
    }
}

fn default_interface(family: ADDRESS_FAMILY, tun: u64) -> Option<u32> {
    unsafe {
        let mut table = std::ptr::null_mut();
        if GetIpForwardTable2(family, &mut table).0 != 0 {
            return None;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let best = rows
            .iter()
            .filter(|r| r.DestinationPrefix.PrefixLength == 0 && r.InterfaceLuid.Value != tun)
            .filter_map(|r| {
                let mut link = MIB_IF_ROW2 { InterfaceLuid: r.InterfaceLuid, ..Default::default() };
                if GetIfEntry2(&mut link).0 != 0 || link.OperStatus != IfOperStatusUp {
                    return None;
                }
                let mut iface = MIB_IPINTERFACE_ROW::default();
                InitializeIpInterfaceEntry(&mut iface);
                iface.Family = family;
                iface.InterfaceLuid = r.InterfaceLuid;
                if GetIpInterfaceEntry(&mut iface).0 != 0 {
                    return None;
                }
                Some((u64::from(r.Metric) + u64::from(iface.Metric), r.InterfaceIndex))
            })
            .min();
        FreeMibTable(table.cast());
        best.map(|(_, index)| index)
    }
}

/// Настоящая сеть компьютера, не считая нашего адаптера.
pub fn physical(tun: u64) -> Physical {
    let mut found = Physical {
        v4: default_interface(AF_INET, tun),
        v6: default_interface(AF_INET6, tun),
        ..Default::default()
    };
    let wanted = [found.v4, found.v6];
    let mut size = 32 * 1024u32;
    for _ in 0..4 {
        // u64 ради выравнивания структур.
        let mut buffer = vec![0u64; size as usize / 8 + 1];
        let head = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_FRIENDLY_NAME;
        let code = unsafe { GetAdaptersAddresses(AF_UNSPEC.0.into(), flags, None, Some(head), &mut size) };
        if code == 111 {
            continue;
        }
        if code != 0 {
            break;
        }
        let mut next: *const IP_ADAPTER_ADDRESSES_LH = head;
        while !next.is_null() {
            unsafe {
                let a = &*next;
                next = a.Next;
                let index = a.Anonymous1.Anonymous.IfIndex;
                if !wanted.contains(&Some(index)) && !wanted.contains(&Some(a.Ipv6IfIndex)) {
                    continue;
                }
                let mut ip = a.FirstUnicastAddress;
                while !ip.is_null() {
                    found.addresses.extend(sockaddr((*ip).Address.lpSockaddr).map(|a| a.ip()));
                    ip = (*ip).Next;
                }
                let mut dns = a.FirstDnsServerAddress;
                while !dns.is_null() {
                    // fec0::/10 — заглушки Windows, за ними никого нет.
                    found.dns.extend(
                        sockaddr((*dns).Address.lpSockaddr)
                            .filter(|a| !matches!(a.ip(), IpAddr::V6(ip) if ip.segments()[0] & 0xffc0 == 0xfec0))
                            .map(|a| SocketAddr::new(a.ip(), 53)),
                    );
                    dns = (*dns).Next;
                }
            }
        }
        break;
    }
    // Временные адреса IPv6 меняются сами по себе, это не смена сети.
    found.addresses.retain(|a| a.is_ipv4());
    found.addresses.sort();
    found.dns.dedup();
    found
}

fn inet(ip: IpAddr) -> SOCKADDR_INET {
    let mut out = SOCKADDR_INET::default();
    match ip {
        IpAddr::V4(ip) => {
            out.Ipv4.sin_family = AF_INET;
            out.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());
        }
        IpAddr::V6(ip) => {
            out.Ipv6.sin6_family = AF_INET6;
            out.Ipv6.sin6_addr.u.Byte = ip.octets();
        }
    }
    out
}

/// Адрес, размер пакета и приоритет адаптера. Маршрутов ещё нет, интернет не затронут.
pub fn configure(luid: u64, ip: IpAddr, mtu: u32) -> Result<(), String> {
    let family = if ip.is_ipv4() { AF_INET } else { AF_INET6 };
    let luid = NET_LUID_LH { Value: luid };
    unsafe {
        let mut address = MIB_UNICASTIPADDRESS_ROW::default();
        InitializeUnicastIpAddressEntry(&mut address);
        address.InterfaceLuid = luid;
        address.Address = inet(ip);
        address.OnLinkPrefixLength = if ip.is_ipv4() { 32 } else { 128 };
        address.DadState = IpDadStatePreferred;
        let code = CreateUnicastIpAddressEntry(&address);
        if code != ERROR_OBJECT_ALREADY_EXISTS {
            check(code, "адрес адаптера")?;
        }
        let mut iface = MIB_IPINTERFACE_ROW::default();
        InitializeIpInterfaceEntry(&mut iface);
        iface.Family = family;
        iface.InterfaceLuid = luid;
        check(GetIpInterfaceEntry(&mut iface), "параметры адаптера")?;
        iface.SitePrefixLength = 0;
        iface.NlMtu = mtu;
        iface.UseAutomaticMetric = false;
        iface.Metric = 0;
        iface.DadTransmits = 0;
        iface.RouterDiscoveryBehavior = RouterDiscoveryDisabled;
        check(SetIpInterfaceEntry(&mut iface), "параметры адаптера")
    }
}

/// С этого момента новые соединения идут в адаптер VPN.
pub fn route_all(luid: u64, ipv6: bool) -> Result<(), String> {
    unsafe {
        let any: IpAddr = if ipv6 { Ipv6Addr::UNSPECIFIED.into() } else { Ipv4Addr::UNSPECIFIED.into() };
        let mut route = MIB_IPFORWARD_ROW2::default();
        InitializeIpForwardEntry(&mut route);
        route.InterfaceLuid = NET_LUID_LH { Value: luid };
        route.DestinationPrefix = IP_ADDRESS_PREFIX { Prefix: inet(any), PrefixLength: 0 };
        route.NextHop = inet(any);
        route.Metric = 0;
        let code = CreateIpForwardEntry2(&route);
        if code == ERROR_OBJECT_ALREADY_EXISTS { Ok(()) } else { check(code, "маршрут VPN") }
    }
}

pub fn set_dns(index: u32, servers: &[IpAddr]) -> Result<(), String> {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    for (i, ip) in servers.iter().enumerate() {
        let family = if ip.is_ipv4() { "ipv4" } else { "ipv6" };
        let first = !servers[..i].iter().any(|other| other.is_ipv4() == ip.is_ipv4());
        let mut command = Command::new(format!(r"{system}\System32\netsh.exe"));
        command.args(["interface", family]);
        if first {
            command.args(["set", "dnsservers", &format!("name={index}"), "source=static"]);
            command.args([&format!("address={ip}"), "register=none", "validate=no"]);
        } else {
            command.args(["add", "dnsservers", &format!("name={index}"), &format!("address={ip}"), "validate=no"]);
        }
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let out = command.output().map_err(|e| format!("netsh: {e}"))?;
        if !out.status.success() {
            return Err(format!("DNS адаптера: {}", String::from_utf8_lossy(&out.stdout).trim()));
        }
    }
    unsafe {
        #[link(name = "dnsapi")]
        unsafe extern "system" {
            fn DnsFlushResolverCache() -> i32;
        }
        DnsFlushResolverCache();
    }
    Ok(())
}
