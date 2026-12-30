//! The structures of `libproc` (`sys/proc_info.h`) that name the programs of a connection, read by the place of each field.

const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

fn at<const LENGTH: usize>(bytes: &[u8], place: usize) -> Option<[u8; LENGTH]> {
    bytes.get(place..place + LENGTH)?.try_into().ok()
}

fn number(bytes: &[u8], place: usize) -> Option<u32> {
    at(bytes, place).map(u32::from_ne_bytes)
}

/// `struct proc_bsdinfo`.
pub mod process {
    use super::{at, number};

    pub const SIZE: usize = 136;
    const PARENT: usize = 16;
    const USER: usize = 20;
    const STARTED_S: usize = 120;
    const STARTED_US: usize = 128;
    const US_PER_S: u64 = 1_000_000;

    #[derive(Debug, PartialEq)]
    pub struct Process {
        pub parent: u32,
        pub user: u32,
        pub started: u64,
    }

    pub fn read(bytes: &[u8]) -> Option<Process> {
        let long = |place: usize| at(bytes, place).map(u64::from_ne_bytes);
        let started = long(STARTED_S)?.checked_mul(US_PER_S)?.checked_add(long(STARTED_US)?)?;
        Some(Process { parent: number(bytes, PARENT)?, user: number(bytes, USER)?, started })
    }
}

/// `struct proc_fdinfo`, one for each open file.
pub mod files {
    use super::number;

    pub const SIZE: usize = 8;
    const KIND: usize = 4;
    const SOCKET: u32 = 2;

    /// The numbers of those that are sockets.
    pub fn sockets(bytes: &[u8]) -> Vec<i32> {
        let is_socket = |file: &&[u8]| number(file, KIND) == Some(SOCKET);
        bytes.chunks_exact(SIZE).filter(is_socket).filter_map(|file| Some(number(file, 0)? as i32)).collect()
    }
}

/// `struct socket_fdinfo`: a `proc_fileinfo` (24 bytes), then a `socket_info`, whose last part is a `tcp_sockinfo` here.
pub mod socket {
    use super::{at, number, LOOPBACK};

    pub const SIZE: usize = 792;
    const SOCKET: usize = 24;
    const KIND: usize = SOCKET + 232;
    const TCP: usize = SOCKET + 240;
    const REMOTE_PORT: usize = TCP;
    const LOCAL_PORT: usize = TCP + 4;
    /// The last four of the sixteen bytes of an address: an IPv4 one stands there.
    const REMOTE_ADDRESS: usize = TCP + 44;
    const LOCAL_ADDRESS: usize = TCP + 60;
    const STATE: usize = TCP + 80;
    const IS_TCP: u32 = 2;
    const LISTENS: u32 = 1;

    /// A TCP socket with its end on 127.0.0.1.
    #[derive(Debug, PartialEq)]
    pub struct Socket {
        pub local: u16,
        /// The port of 127.0.0.1 it is connected to.
        pub remote: Option<u16>,
        pub listens: bool,
    }

    pub fn read(bytes: &[u8]) -> Option<Socket> {
        // A port stands in the first two bytes of its number, the high one first.
        let port = |place: usize| at(bytes, place).map(u16::from_be_bytes);
        let is_own = |place: usize| at(bytes, place) == Some(LOOPBACK);
        if number(bytes, KIND)? != IS_TCP || !is_own(LOCAL_ADDRESS) {
            return None;
        }
        let remote = if is_own(REMOTE_ADDRESS) { port(REMOTE_PORT) } else { None };
        Some(Socket { local: port(LOCAL_PORT)?, remote, listens: number(bytes, STATE)? == LISTENS })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut [u8], place: usize, value: &[u8]) {
        bytes[place..place + value.len()].copy_from_slice(value);
    }

    fn tcp(local: ([u8; 4], u16), remote: ([u8; 4], u16), state: u32) -> Vec<u8> {
        let mut bytes = vec![0; socket::SIZE];
        put(&mut bytes, 256, &2u32.to_ne_bytes());
        put(&mut bytes, 264, &remote.1.to_be_bytes());
        put(&mut bytes, 268, &local.1.to_be_bytes());
        put(&mut bytes, 308, &remote.0);
        put(&mut bytes, 324, &local.0);
        put(&mut bytes, 344, &state.to_ne_bytes());
        bytes
    }

    #[test]
    fn a_socket_of_this_machine_is_read_and_any_other_is_none() {
        const DOOR: u16 = 28_457;
        const ESTABLISHED: u32 = 4;
        let (own, all) = ([127, 0, 0, 1], [0; 4]);
        assert_eq!(socket::read(&tcp((own, 50_000), (own, DOOR), ESTABLISHED)), Some(socket::Socket { local: 50_000, remote: Some(DOOR), listens: false }));
        assert_eq!(socket::read(&tcp((own, DOOR), (all, 0), 1)), Some(socket::Socket { local: DOOR, remote: None, listens: true }));
        assert_eq!(socket::read(&tcp((all, DOOR), (all, 0), 1)), None, "one that listens on every address");
        let mut other_kind = tcp((own, DOOR), (all, 0), 1);
        put(&mut other_kind, 256, &1u32.to_ne_bytes());
        assert_eq!(socket::read(&other_kind), None);
        assert_eq!(socket::read(&tcp((own, DOOR), (all, 0), 1)[..300]), None, "a structure cut short");
    }

    #[test]
    fn a_process_is_read_with_its_start_to_the_microsecond() {
        let mut bytes = vec![0; process::SIZE];
        put(&mut bytes, 16, &7u32.to_ne_bytes());
        put(&mut bytes, 20, &501u32.to_ne_bytes());
        put(&mut bytes, 120, &1_700_000_000u64.to_ne_bytes());
        put(&mut bytes, 128, &25u64.to_ne_bytes());
        assert_eq!(process::read(&bytes), Some(process::Process { parent: 7, user: 501, started: 1_700_000_000_000_025 }));
        assert_eq!(process::read(&bytes[..130]), None);
    }

    #[test]
    fn only_the_sockets_of_the_open_files_are_named() {
        let bytes: Vec<u8> = [(0u32, 1u32), (5, 2), (6, 1), (9, 2)].iter().flat_map(|(file, kind)| [file.to_ne_bytes(), kind.to_ne_bytes()].concat()).collect();
        assert_eq!(files::sockets(&bytes), [5, 9]);
    }
}
