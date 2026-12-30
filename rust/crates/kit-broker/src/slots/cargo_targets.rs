//! The targets a cargo command line selects, and whether a file under a package's `tests/` directory can be read by them
//! (scripts/broker/cargo-targets.mjs).

use std::sync::{Arc, LazyLock};

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_shell::js::SPACE_CLASS;
use regex::Regex;
use serde_json::{json, Value};

use crate::path_relative::relative;
use crate::rust_modules::{norm, parse, walk};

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

pub(super) fn package_dir(path: &str) -> Option<String> {
    let style = Style::native();
    let mut dir = jspath::dirname(style, path);
    while jspath::dirname(style, &dir) != dir {
        if local_files::exists(&join(&[&dir, "Cargo.toml"])) {
            return Some(dir);
        }
        dir = jspath::dirname(style, &dir);
    }
    None
}

fn read(file: &str) -> String {
    local_files::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// The root file of a target of the folder `dir`, `<dir>/<name>.rs` or `<dir>/<name>/main.rs`.
fn target_root(pkg: &str, dir: &str, name: &str) -> Option<String> {
    [join(&[pkg, dir, &format!("{name}.rs")]), join(&[pkg, dir, name, "main.rs"])].into_iter().find(|p| local_files::exists(p))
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
    let Some(mut roots) = tests.iter().map(|t| target_root(&pkg, "tests", t)).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let word: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let Ok(mentions) = Regex::new(&format!(r"(?-u:\b)mod[{SPACE_CLASS}]+{word}(?-u:\b)")) else { return false };
    if roots.iter().any(|r| mentions.is_match(&read(r))) {
        return false;
    }
    // An example or a bench can load a test file by a path attribute.
    for (kind, dir) in [("examples", "examples"), ("benches", "benches")] {
        let named = targets.and_then(|t| t.get(kind)).and_then(Value::as_array);
        roots.extend(named.into_iter().flatten().filter_map(Value::as_str).filter_map(|t| target_root(&pkg, dir, t)));
    }
    let declared = |file: &str| Some(parse(&read(file))).filter(|d| !d.unwalkable).map(Arc::new);
    walk(&roots, path, |file| local_files::exists(file), declared).is_some_and(|reached| !reached.contains(&norm(path)))
}
