//! Cargo's error stream, passed on byte for byte as it comes, and what its lines say of the build: compiled, running, or
//! compiling the documentation's tests (scripts/broker/test-run-phase.mjs).

use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::LazyLock;
use std::thread;

use regex::Regex;

static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("fixed pattern"));
static TEST_STARTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Running\s+[^`\s].*\(.+\)\s*$").expect("fixed pattern"));
static PROGRAM_STARTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Running `").expect("fixed pattern"));
static DOC_TESTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Doc-tests\s+\S").expect("fixed pattern"));
static CRATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:Compiling|Checking) (\S+) v[0-9]").expect("fixed pattern"));
static ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^error(?:\[(E[0-9]{4})\])?: ").expect("fixed pattern"));
const PART_BYTES: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// A test program starts: nothing reads the sources from here on.
    TestStarted,
    /// The program of a `cargo run` starts.
    ProgramStarted,
    /// The documentation's tests are compiled from the sources.
    DocTests,
    /// This crate is compiled now.
    Crate(String),
    /// A compile error, or cargo's own.
    Error(String),
}

/// The compiler's code of an error line, such as `E0308`.
pub fn error_code(line: &str) -> Option<String> {
    ERROR.captures(line)?.get(1).map(|code| code.as_str().to_string())
}

pub fn read_line(line: &str) -> Option<Said> {
    let line = COLOR.replace_all(line, "");
    if let Some(named) = CRATE.captures(&line) {
        Some(Said::Crate(named[1].to_string()))
    } else if TEST_STARTED.is_match(&line) {
        Some(Said::TestStarted)
    } else if PROGRAM_STARTED.is_match(&line) {
        Some(Said::ProgramStarted)
    } else if DOC_TESTS.is_match(&line) {
        Some(Said::DocTests)
    } else {
        ERROR.is_match(&line).then(|| Said::Error(line.trim_end().to_string()))
    }
}

fn pass_on(mut from: impl Read, mut to: impl Write, said: &Sender<Said>) {
    let mut part = [0; PART_BYTES];
    let mut rest: Vec<u8> = Vec::new();
    loop {
        let read = match from.read(&mut part) {
            Ok(0) => return,
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return,
        };
        // Nobody reads this command's errors any more; the build goes on.
        let _ = to.write_all(&part[..read]).and_then(|()| to.flush());
        rest.extend_from_slice(&part[..read]);
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = rest.drain(..=end).collect();
            if let Some(what) = read_line(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n'])) {
                let _ = said.send(what);
            }
        }
    }
}

/// Passes `from` on to `to` in a thread. The answer closes when `from` ends.
pub fn watch(from: impl Read + Send + 'static, to: impl Write + Send + 'static) -> Receiver<Said> {
    let (send, said) = mpsc::channel();
    thread::spawn(move || pass_on(from, to, &send));
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargos_lines_say_where_the_build_is() {
        assert_eq!(read_line("     Running unittests src\\lib.rs (target\\debug\\deps\\a-1.exe)"), Some(Said::TestStarted));
        assert_eq!(read_line("\u{1b}[1m\u{1b}[32m     Running\u{1b}[0m tests/a.rs (target/debug/deps/a-1)"), Some(Said::TestStarted));
        assert_eq!(read_line("     Running `target\\debug\\probe.exe (x)`"), Some(Said::ProgramStarted));
        assert_eq!(read_line("   Doc-tests game"), Some(Said::DocTests));
        assert_eq!(read_line("   Compiling game v0.1.0 (D:\\game)"), Some(Said::Crate("game".into())));
        assert_eq!(read_line("error[E0308]: mismatched types"), Some(Said::Error("error[E0308]: mismatched types".into())));
        assert_eq!(read_line("Running late (as always)"), Some(Said::TestStarted), "a program's own line reads the same, after the first");
        assert_eq!(read_line("test a ... ok"), None);
    }

    #[test]
    fn every_byte_is_passed_on_and_a_line_split_in_two_is_read_whole() {
        struct Parts(Vec<&'static [u8]>);
        impl Read for Parts {
            fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let part = self.0.remove(0);
                into[..part.len()].copy_from_slice(part);
                Ok(part.len())
            }
        }
        let (send, said) = mpsc::channel();
        let mut out = Vec::new();
        pass_on(Parts(vec![b"   Compi", b"ling a v1\r\n\xff\xfe no line", b" end"]), &mut out, &send);
        drop(send);
        assert_eq!(out, b"   Compiling a v1\r\n\xff\xfe no line end");
        assert_eq!(said.iter().collect::<Vec<_>>(), [Said::Crate("a".into())]);
    }
}
