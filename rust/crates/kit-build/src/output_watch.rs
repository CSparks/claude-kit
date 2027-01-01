//! What the lines of cargo's error stream say of the build: compiled, running, or compiling the documentation's tests
//! (scripts/broker/test-run-phase.mjs). [`crate::error_pipe`] reads the stream.

use std::sync::LazyLock;

use regex::Regex;

use crate::stale_link::said_by_linker;

static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("fixed pattern"));
static STARTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Running (?:`|\s*[^`\s].*\(.+\)\s*$)").expect("fixed pattern"));
static COMPILED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Finished .*target\(s\) in ").expect("fixed pattern"));
static DOC_TESTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*Doc-tests\s+\S").expect("fixed pattern"));
static CRATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:Compiling|Checking) (\S+) v[0-9]").expect("fixed pattern"));
static ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^error(?:\[(E[0-9]{4})\])?: ").expect("fixed pattern"));
/// The short form of a compiler's error, and the site under a long one.
static SITE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":[0-9]+:[0-9]+: error[\[:]|^\s*--> ").expect("fixed pattern"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// All the call names is compiled.
    Compiled,
    /// A test program or the program of a `cargo run` starts. A verbose cargo says the same of each compiler call.
    Started,
    /// The documentation's tests are compiled from the sources.
    DocTests,
    /// This crate is compiled now.
    Crate(String),
    /// A compile error, or cargo's own.
    Error(String),
    /// A line that says where an error is.
    Site(String),
    /// What a failed link says of stale units.
    Linker(String),
}

/// The compiler's code of an error line, such as `E0308`.
pub fn error_code(line: &str) -> Option<String> {
    ERROR.captures(line)?.get(1).map(|code| code.as_str().to_string())
}

pub fn read_line(line: &str) -> Option<Said> {
    let line = COLOR.replace_all(line, "");
    if let Some(named) = CRATE.captures(&line) {
        Some(Said::Crate(named[1].to_string()))
    } else if COMPILED.is_match(&line) {
        Some(Said::Compiled)
    } else if STARTED.is_match(&line) {
        Some(Said::Started)
    } else if DOC_TESTS.is_match(&line) {
        Some(Said::DocTests)
    } else if ERROR.is_match(&line) {
        Some(Said::Error(line.trim_end().to_string()))
    } else if SITE.is_match(&line) {
        Some(Said::Site(line.trim_end().to_string()))
    } else {
        said_by_linker(&line).map(Said::Linker)
    }
}

/// Reads one cargo's lines in order, and leaves out the compiler calls that a verbose one names as if programs started.
#[derive(Default)]
pub struct Reader {
    is_compiled: bool,
}

impl Reader {
    pub fn said(&mut self, line: &str) -> Option<Said> {
        let said = read_line(line)?;
        match said {
            Said::Compiled => self.is_compiled = true,
            Said::DocTests => self.is_compiled = false,
            Said::Started if !self.is_compiled => return None,
            _ => {}
        }
        Some(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargos_lines_say_where_the_build_is() {
        assert_eq!(read_line("     Running unittests src\\lib.rs (target\\debug\\deps\\a-1.exe)"), Some(Said::Started));
        assert_eq!(read_line("\u{1b}[1m\u{1b}[32m     Running\u{1b}[0m tests/a.rs (target/debug/deps/a-1)"), Some(Said::Started));
        assert_eq!(read_line("     Running `target\\debug\\probe.exe (x)`"), Some(Said::Started));
        assert_eq!(read_line("    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.30s"), Some(Said::Compiled));
        assert_eq!(read_line("   Doc-tests game"), Some(Said::DocTests));
        assert_eq!(read_line("   Compiling game v0.1.0 (D:\\game)"), Some(Said::Crate("game".into())));
        assert_eq!(read_line("error[E0308]: mismatched types"), Some(Said::Error("error[E0308]: mismatched types".into())));
        assert_eq!(read_line("Running late (as always)"), Some(Said::Started), "a program's own line reads the same, after the first");
        assert_eq!(read_line("test a ... ok"), None);
    }

    /// Lines cargo 1.94 printed, its paths cut short.
    #[test]
    fn a_compiler_call_a_verbose_cargo_names_is_no_start() {
        const RUSTC: &str = "     Running `C:\\rust\\bin\\rustc.exe --crate-name game --edition=2021 'src\\lib.rs' --emit=dep-info,link`";
        const COMPILING: &str = "   Compiling game v0.1.0 (C:\\game)";
        let read = |lines: &[&str]| {
            let mut reader = Reader::default();
            lines.iter().filter_map(|line| reader.said(line)).collect::<Vec<_>>()
        };
        let compiled = [Said::Crate("game".into()), Said::Compiled, Said::Started];
        let run = [COMPILING, RUSTC, RUSTC, "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.50s", "     Running `C:/node.exe 'C:/copy.mjs' 'C:\\game\\target\\debug\\game.exe'`"];
        assert_eq!(read(&run), compiled);
        let test = [COMPILING, RUSTC, "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.30s", "     Running `C:\\game\\target\\debug\\deps\\game-007c.exe is_one`"];
        assert_eq!(read(&test), compiled);
        let doc = [&test[..], &["   Doc-tests game", "     Running `C:\\rust\\bin\\rustdoc.exe --edition=2021 --test 'src\\lib.rs'`"]].concat();
        assert_eq!(read(&doc), [&compiled[..], &[Said::DocTests]].concat(), "rustdoc reads the sources");
    }
}
