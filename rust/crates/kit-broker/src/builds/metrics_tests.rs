//! Which logs a result record may name.

use kit_base::jspath::Style;

use super::*;
use crate::scratch::Scratch;

#[test]
fn a_log_under_the_target_folder_is_read_and_nothing_else() {
    let scratch = Scratch::new("logs");
    let target = scratch.path("target");
    let log = scratch.write("target/broker/logs/a.log", "Finished dev in 1s\n");
    let outside = scratch.write("secret.txt", "secret");
    assert_eq!(read_log(&log, &target).as_deref(), Some(b"Finished dev in 1s\n".as_slice()));
    let spaced = scratch.write("Chris Sparks (x86)/target/a b.log", "ok\n");
    assert!(read_log(&spaced, &scratch.path("Chris Sparks (x86)/target")).is_some(), "{spaced}");
    let climbing = jspath::join(Style::native(), &[&target, "x"]) + "/../../secret.txt";
    let refused = [
        outside.as_str(),
        climbing.as_str(),
        "\\\\server\\share\\a.log",
        "//server/share/a.log",
        "\\/server/share/a.log",
        "/\\server\\share\\a.log",
        "\\??\\UNC\\server\\share\\a.log",
        "\\\\?\\C:\\a.log",
        "\\\\.\\pipe\\x",
        "broker/logs/a.log",
        &scratch.path("target/broker/logs"),
    ];
    for path in refused {
        assert_eq!(read_log(path, &target), None, "{path}");
    }
    if cfg!(windows) {
        assert_eq!(read_log(&scratch.path("target/NUL"), &target), None);
        assert_eq!(read_log(&scratch.path("target/com1.log"), &target), None);
    }
}

#[test]
fn a_long_log_gives_its_end() {
    let scratch = Scratch::new("long-log");
    let head = "x".repeat(MAX_LOG_BYTES as usize);
    let log = scratch.write("target/long.log", &format!("{head}Finished dev in 2s\n"));
    let bytes = read_log(&log, &scratch.path("target")).expect("read");
    assert_eq!(bytes.len() as u64, MAX_LOG_BYTES);
    assert!(bytes.ends_with(b"Finished dev in 2s\n"));
}
