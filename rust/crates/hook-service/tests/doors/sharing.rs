//! The other way to ask for a port that is in use.

use std::net::TcpListener;
use std::os::windows::io::FromRawSocket;

use windows_sys::Win32::Networking::WinSock::{bind, listen, setsockopt, socket, AF_INET, IN_ADDR, IN_ADDR_0, SOCKADDR_IN, SOCK_STREAM, SOL_SOCKET, SO_REUSEADDR};

/// Listens on `port` as a program that asks to share it (`SO_REUSEADDR`), if the system lets it.
pub fn shared(address: [u8; 4], port: u16) -> Option<TcpListener> {
    let yes = 1i32;
    let address = IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from_ne_bytes(address) } };
    let address = SOCKADDR_IN { sin_family: AF_INET, sin_port: port.to_be(), sin_addr: address, sin_zero: [0; 8] };
    // SAFETY: each structure outlives its call and is passed with its own size; the listener owns the socket.
    unsafe {
        let socket = socket(i32::from(AF_INET), SOCK_STREAM, 0);
        let listener = TcpListener::from_raw_socket(socket as _);
        assert_eq!(setsockopt(socket, SOL_SOCKET, SO_REUSEADDR, (&raw const yes).cast(), 4), 0);
        (bind(socket, (&raw const address).cast(), size_of::<SOCKADDR_IN>() as i32) == 0 && listen(socket, 8) == 0).then_some(listener)
    }
}
