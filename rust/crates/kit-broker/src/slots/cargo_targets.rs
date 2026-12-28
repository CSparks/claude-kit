//! The targets a cargo command line selects, and whether a file under a package's `tests/` directory can be read by them
//! (scripts/broker/cargo-targets.mjs).

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_shell::js::SPACE_CLASS;
use regex::Regex;
use serde_json::{json, Value};

use crate::path_relative::relative;

static DOUBT: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    Regex::new(&format!(r"#[{s}]*\[[{s}]*path(?-u:\b)|(?-u:\b)include![{s}]*\(")).expect("fixed pattern")
});
static TEST_TABLE: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    Regex::new(&format!(r"(?:^|[\n\r\x{{2028}}\x{{2029}}])[{s}]*\[\[test\]\]")).expect("fixed pattern")
});

const WIDE: [&str; 6] = ["--tests", "--bins", "--examples", "--benches", "--all-targets", "--doc"];

/// The named targets of a command line, as a hold records them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub lib: bool,
    pub tests: Vec<String>,
    pub bins: Vec<String>,
    pub examples: Vec<String>,
    pub benches: Vec<String>,
}

impl Targets {
    /// `None` when the call builds every target of a kind.
    pub fn selected_by(args: &[String]) -> Option<Targets> {
        let mut found = Targets::default();
        let mut own = args.iter().take_while(|a| *a != "--");
        while let Some(arg) = own.next() {
            if WIDE.contains(&arg.as_str()) {
                return None;
            }
            if arg == "--lib" {
                found.lib = true;
                continue;
            }
            let (flag, inline) = arg.split_once('=').map_or((arg.as_str(), None), |(flag, value)| (flag, Some(value)));
            let names = match flag {
                "--test" => &mut found.tests,
                "--bin" => &mut found.bins,
                "--example" => &mut found.examples,
                "--bench" => &mut found.benches,
                _ => continue,
            };
            let name = inline.map(str::to_string).or_else(|| own.next().cloned()).filter(|name| !name.is_empty())?;
            names.push(name);
        }
        (found != Targets::default()).then_some(found)
    }

    pub fn to_value(&self) -> Value {
        json!({ "lib": self.lib, "tests": self.tests, "bins": self.bins, "examples": self.examples, "benches": self.benches })
    }
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn package_dir(path: &str) -> Option<String> {
    let style = Style::native();
    let mut dir = jspath::dirname(style, path);
    while jspath::dirname(style, &dir) != dir {
        if Path::new(&join(&[&dir, "Cargo.toml"])).exists() {
            return Some(dir);
        }
        dir = jspath::dirname(style, &dir);
    }
    None
}

fn read(file: &str) -> String {
    std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// The root file of a test target, `tests/<name>.rs` or `tests/<name>/main.rs`.
fn test_root(pkg: &str, name: &str) -> Option<String> {
    [join(&[pkg, "tests", &format!("{name}.rs")]), join(&[pkg, "tests", name, "main.rs"])].into_iter().find(|p| Path::new(p).exists())
}

/// True only when the absolute `path` sits under a package's `tests/` directory and no selected test target can read it;
/// any doubt is false and the write stays held. `targets` is the hold record's selection.
pub fn test_file_unread(path: &str, targets: Option<&Value>) -> bool {
    let Some(tests) = targets.and_then(|t| t.get("tests")).and_then(Value::as_array) else { return false };
    let tests: Vec<&str> = tests.iter().filter_map(Value::as_str).collect();
    let Some(pkg) = package_dir(path) else { return false };
    if TEST_TABLE.is_match(&read(&join(&[&pkg, "Cargo.toml"]))) {
        return false;
    }
    let way = relative(Style::native(), &pkg, path).replace('\\', "/");
    let parts: Vec<&str> = way.split('/').collect();
    if parts[0] != "tests" || parts.len() < 2 {
        return false;
    }
    let name = if parts.len() == 2 { parts[1].strip_suffix(".rs").unwrap_or(parts[1]) } else { parts[1] };
    if tests.contains(&name) {
        return false;
    }
    let roots: Vec<Option<String>> = tests.iter().map(|t| test_root(&pkg, t)).collect();
    if roots.iter().any(Option::is_none) {
        return false;
    }
    let word: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let Ok(mentions) = Regex::new(&format!(r"(?-u:\b)mod[{SPACE_CLASS}]+{word}(?-u:\b)")) else { return false };
    !roots.iter().flatten().map(|r| read(r)).any(|text| DOUBT.is_match(&text) || mentions.is_match(&text))
}
