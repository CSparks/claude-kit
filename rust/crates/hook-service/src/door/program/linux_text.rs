//! The texts of `/proc` that name the programs of a connection.

/// `127.0.0.1` as the tables have it: the four bytes of the address read as one number of this machine.
fn loopback() -> String {
    format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]))
}

/// The same address in the table of IPv6, which a socket of both kinds has it in.
fn mapped_loopback() -> String {
    format!("{:016X}{:08X}{}", 0, u32::from_ne_bytes([0, 0, 0xFF, 0xFF]), loopback())
}

/// The port of `<address>:<port>` when the address is this machine's own.
fn port_of(end: &str) -> Option<u16> {
    let (address, port) = end.split_once(':')?;
    (address == loopback() || address == mapped_loopback()).then(|| u16::from_str_radix(port, 16).ok())?
}

const LISTENS: &str = "0A";

/// The number of the socket of the first row of `/proc/net/tcp` that `is_it`. A closed connection has none.
fn socket(table: &str, is_it: impl Fn(&str, &str, &str) -> bool) -> Option<u64> {
    table.lines().find_map(|line| {
        let columns: Vec<&str> = line.split_whitespace().collect();
        let [_, local, remote, state, _, _, _, _, _, socket, ..] = columns[..] else { return None };
        socket.parse().ok().filter(|socket| *socket != 0 && is_it(local, remote, state))
    })
}

/// The end of the connection from the port `from` to the port `to` that is at `from`.
pub fn caller_socket(table: &str, from: u16, to: u16) -> Option<u64> {
    socket(table, |local, remote, state| state != LISTENS && port_of(local) == Some(from) && port_of(remote) == Some(to))
}

pub fn listener_socket(table: &str, port: u16) -> Option<u64> {
    socket(table, |local, _, state| state == LISTENS && port_of(local) == Some(port))
}

pub struct Stat {
    pub parent: u32,
    pub started: u64,
}

/// Of `/proc/<pid>/stat`. The program's name stands in brackets and may hold any character.
pub fn stat_of(text: &str) -> Option<Stat> {
    const PARENT: usize = 1;
    const STARTED: usize = 19;
    let fields: Vec<&str> = text.rsplit_once(')')?.1.split_whitespace().collect();
    Some(Stat { parent: fields.get(PARENT)?.parse().ok()?, started: fields.get(STARTED)?.parse().ok()? })
}

/// The file of `/proc/<pid>/exe`, also when an update has removed it since.
pub fn path_of(link: &str) -> &str {
    link.strip_suffix(" (deleted)").unwrap_or(link)
}

#[cfg(all(test, target_endian = "little"))]
mod tests {
    use super::*;

    const HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     \n";
    const TABLE: &str = "   0: 3600007F:0035 00000000:0000 0A 00000000:00000000 00:00000000 00000000   991        0 4540 1 ffff8f1e8f61ad00 100 0 0 10 5                      \n   \
        1: 0100007F:6F29 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10255 1 ffff8f1fd073ad00 100 0 0 10 0                     \n   \
        2: 00000000:6F2A 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 10256 1 ffff8f1fd073ad00 100 0 0 10 0                     \n   \
        3: 0100007F:C350 0100007F:6F29 06 00000000:00000000 03:00000F6F 00000000     0        0 0 3 ffff8f1e8f61ec00                                      \n   \
        4: 0100007F:6F29 0100007F:C351 01 00000000:00000000 00:00000000 00000000  1000        0 777 1 ffff8f1e8f61ec00 20 4 30 10 -1                     \n   \
        5: 0100007F:C351 0100007F:6F29 01 00000000:00000000 00:00000000 00000000  1000        0 888 1 ffff8f1e8f61ec00 20 4 30 10 -1                     \n";
    const DOOR: u16 = 28_457;

    #[test]
    fn the_end_that_called_is_told_from_the_end_that_answers() {
        let table = format!("{HEAD}{TABLE}");
        assert_eq!(caller_socket(&table, 0xC351, DOOR), Some(888));
        assert_eq!(caller_socket(&table, DOOR, 0xC351), Some(777));
        assert_eq!(caller_socket(&table, 0xC350, DOOR), None, "a closed connection belongs to nobody");
        assert_eq!(caller_socket(&table, 0xC352, DOOR), None);
        let both_kinds = "   0: 0000000000000000FFFF00000100007F:C351 0000000000000000FFFF00000100007F:6F29 01 00000000:00000000 00:00000000 00000000  1000        0 999 1 ffff8f1e8f61ec00 20 4 30 10 -1\n";
        assert_eq!(caller_socket(both_kinds, 0xC351, DOOR), Some(999));
    }

    #[test]
    fn only_a_listener_on_the_very_address_has_the_port() {
        let table = format!("{HEAD}{TABLE}");
        assert_eq!(listener_socket(&table, DOOR), Some(10_255));
        assert_eq!(listener_socket(&table, DOOR + 1), None, "one that listens on every address");
        assert_eq!(listener_socket(&table, 0x35), None, "127.0.0.54");
        assert_eq!(listener_socket(HEAD, DOOR), None);
    }

    #[test]
    fn the_name_of_a_program_shifts_no_field() {
        for name in ["cat", "a b) R 1 (c", ")"] {
            let stat = stat_of(&format!("414 ({name}) R 320 321 322 34816 323 4194304 78 0 0 0 0 0 0 0 20 0 1 0 419 3346432 384 18446744073709551615 104385070305280 0\n")).unwrap();
            assert_eq!((stat.parent, stat.started), (320, 419), "{name}");
        }
        assert!(stat_of("414 (cat) R 320").is_none() && stat_of("").is_none());
    }

    #[test]
    fn a_program_that_an_update_removed_keeps_its_path() {
        assert_eq!(path_of("/home/ann/.local/bin/claude (deleted)"), "/home/ann/.local/bin/claude");
        assert_eq!(path_of("/usr/bin/cat"), "/usr/bin/cat");
    }
}
