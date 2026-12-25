//! Whether the host word of an ssh call provably names another machine (fail closed): a plain DNS name or an IP that is no
//! loopback, unspecified, link-local or own-interface address. A numeric-looking name, localhost, this machine's name, a
//! local-only suffix, and any word with a quote, expansion, port or scheme is not remote.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};

const LOCAL_SUFFIXES: [&str; 6] = ["local", "localdomain", "lan", "internal", "home.arpa", "localhost"];
const V6_LINK_LOCAL_MASK: u16 = 0xffc0;
const V6_LINK_LOCAL_PREFIX: u16 = 0xfe80;
const V6_TAIL_GROUP: usize = 5;
const V6_MAPPED_GROUP: u16 = 0xffff;

/// True when this machine holds the address: a socket binds only to an address of one of its own interfaces.
fn is_own_address(address: IpAddr) -> bool {
    let shared = address.is_multicast() || address == IpAddr::V4(Ipv4Addr::BROADCAST);
    !shared && UdpSocket::bind((address, 0)).is_ok()
}

fn local_v4(address: Ipv4Addr) -> bool {
    let [first, _, _, _] = address.octets();
    address.is_loopback() || first == 0 || address.is_link_local() || is_own_address(IpAddr::V4(address))
}

fn local_v6(address: Ipv6Addr) -> bool {
    let groups = address.segments();
    let tail = groups[V6_TAIL_GROUP];
    let embedded_v4 = groups[..V6_TAIL_GROUP].iter().all(|&g| g == 0) && (tail == 0 || tail == V6_MAPPED_GROUP);
    let link_local = groups[0] & V6_LINK_LOCAL_MASK == V6_LINK_LOCAL_PREFIX;
    embedded_v4 || link_local || is_own_address(IpAddr::V6(address))
}

#[cfg(windows)]
fn host_name() -> String {
    const PHYSICAL_DNS_HOSTNAME: i32 = 5;
    const CAPACITY: usize = 256;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetComputerNameExW(kind: i32, buffer: *mut u16, size: *mut u32) -> i32;
    }
    let mut buffer = [0u16; CAPACITY];
    let mut size = CAPACITY as u32;
    // SAFETY: `size` holds the length of `buffer`, and on success the count written into it.
    let ok = unsafe { GetComputerNameExW(PHYSICAL_DNS_HOSTNAME, buffer.as_mut_ptr(), &mut size) };
    if ok == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..(size as usize).min(CAPACITY)])
}

#[cfg(unix)]
fn host_name() -> String {
    const CAPACITY: usize = 256;
    extern "C" {
        fn gethostname(name: *mut std::os::raw::c_char, length: usize) -> std::os::raw::c_int;
    }
    let mut buffer = [0u8; CAPACITY];
    // SAFETY: the length passed is the length of `buffer`.
    let failed = unsafe { gethostname(buffer.as_mut_ptr().cast(), CAPACITY) };
    if failed != 0 {
        return String::new();
    }
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(CAPACITY);
    String::from_utf8_lossy(&buffer[..end]).into_owned()
}

fn without_dot(name: &str) -> &str {
    name.strip_suffix('.').unwrap_or(name)
}

fn is_dns_label(label: &str) -> bool {
    !label.is_empty() && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_numeric_label(label: &str) -> bool {
    match label.strip_prefix("0x") {
        Some(hex) => hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        None => !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()),
    }
}

fn remote_dns_name(name: &str) -> bool {
    let bare = without_dot(name);
    let labels: Vec<&str> = bare.split('.').collect();
    if !labels.iter().all(|l| is_dns_label(l)) || labels.last().is_some_and(|l| is_numeric_label(l)) {
        return false;
    }
    let own = host_name().to_lowercase();
    let own = without_dot(&own);
    let own_short = own.split('.').next().unwrap_or("");
    let local_suffix = LOCAL_SUFFIXES
        .iter()
        .any(|suffix| bare == *suffix || bare.strip_suffix(suffix).is_some_and(|head| head.ends_with('.')));
    labels[0] != "localhost" && bare != own && labels[0] != own_short && !local_suffix
}

/// `^[A-Za-z0-9._-]+@` removed.
fn without_user(host: &str) -> &str {
    let name = host.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')).count();
    if name > 0 && host.as_bytes().get(name) == Some(&b'@') {
        &host[name + 1..]
    } else {
        host
    }
}

pub fn is_plain_remote_host(word: &str) -> bool {
    let lower = word.to_lowercase();
    let host = without_user(&lower);
    let bracketed = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    let address = bracketed.unwrap_or(host);
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) if bracketed.is_none() => !local_v4(v4),
        // A dotted tail counts as local.
        Ok(IpAddr::V6(v6)) => !address.contains('.') && !local_v6(v6),
        _ => bracketed.is_none() && !address.contains(':') && remote_dns_name(address),
    }
}
