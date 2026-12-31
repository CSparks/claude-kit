//! The rule by which the push of a framework checkout finds the test of a source file (its scripts/gate/crate-map.mjs): the
//! file holds tests, a test file sits beside it, or a test file names its module. The push asks this of every crate, one with
//! no `test-map.json` too; an entry of the map counts before it (KIT-T2645).

use std::collections::HashMap;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_files::{entries, read_text};
use regex::Regex;

use crate::coverage::{pattern, TEST_FILE};
use crate::repo::Repo;

const PUSH_RULE: &str = "scripts/gate/crate-map.mjs";
/// The folder whose crates the push judges.
const JUDGED: &str = "rust/";

static HOLDS_TESTS: LazyLock<Regex> = LazyLock::new(|| pattern(r"#\[(?:cfg\(test\)|test)\]"));
static INTEGRATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^tests/(?:[^/]+\.rs|[^/]+/main\.rs)$"));

/// Whether the push of this repo judges the crate by this rule.
pub fn judges(repo: &Repo, krate: &str) -> bool {
    krate.starts_with(JUDGED) && repo.exists(PUSH_RULE)
}

/// The module path of a source under `src/`: `src/vehicles/mod.rs` is `vehicles`.
fn module_path(source: &str) -> Vec<&str> {
    let below = source.strip_prefix("src/").unwrap_or(source);
    let mut parts: Vec<&str> = below.strip_suffix(".rs").unwrap_or(below).split('/').collect();
    if parts.last() == Some(&"mod") {
        parts.pop();
    }
    parts
}

fn sits_beside(test: &str, source: &str) -> bool {
    let home = test.strip_suffix("/tests.rs").or_else(|| test.strip_suffix("_tests.rs"));
    home.is_some_and(|home| source == format!("{home}.rs") || source == format!("{home}/mod.rs"))
}

/// A path segment, a `mod` or a name in a `use` list; a bare word is a variable or a comment.
fn mention_of(name: &str) -> Regex {
    let name = regex::escape(name);
    pattern(&format!(r"::{name}(?-u:\b)|(?-u:\b){name}::|(?-u:\b)mod\s+{name}(?-u:\b)|(?-u:\b)use(?-u:\b)[^;]*?[{{,\s]{name}(?-u:\b)"))
}

/// Whether a test file sits beside `source` or names it. `files` are the crate's `.rs` files under `src/` and `tests/`, the
/// test files with their text.
fn is_covered_by(files: &HashMap<String, String>, source: &str) -> bool {
    let module = module_path(source);
    let Some(name) = module.last() else { return false };
    let (word, mention) = (pattern(&format!(r"(?-u:\b){}(?-u:\b)", regex::escape(name))), mention_of(name));
    // The sources that share the module's name, each with a pattern for every part of its path.
    let same_name = files.keys().filter(|file| file.starts_with("src/") && !TEST_FILE.is_match(file) && module_path(file).last() == Some(name));
    let paths: Vec<(&str, Vec<Regex>)> = same_name.map(|file| (file.as_str(), module_path(file).into_iter().map(mention_of).collect())).collect();
    files.iter().any(|(test, text)| {
        if TEST_FILE.is_match(test) {
            return sits_beside(test, source) || word.is_match(text);
        }
        if !INTEGRATION.is_match(test) || !mention.is_match(text) {
            return false;
        }
        // A name several sources share belongs to those whose whole path the test names, and to all when it names none.
        let mut named = paths.iter().filter(|(_, parts)| parts.iter().all(|part| part.is_match(text))).map(|(file, _)| *file).peekable();
        named.peek().is_none() || named.any(|file| file == source)
    })
}

fn collect(dir: &str, below: &str, found: &mut Vec<String>) {
    let Ok(listed) = entries(&jspath::join(Style::native(), &[dir, below])) else { return };
    for entry in listed {
        let child = format!("{below}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            collect(dir, &child, found);
        } else if child.ends_with(".rs") {
            found.push(child);
        }
    }
}

/// The files of one crate, its test files with their text.
pub struct Crate {
    dir: String,
    files: HashMap<String, String>,
}

impl Crate {
    pub fn read(dir: String) -> Crate {
        let mut names = Vec::new();
        ["src", "tests"].iter().for_each(|below| collect(&dir, below, &mut names));
        let mut krate = Crate { dir, files: HashMap::new() };
        for name in names {
            let text = if TEST_FILE.is_match(&name) || INTEGRATION.is_match(&name) { krate.text_of(&name) } else { String::new() };
            krate.files.insert(name, text);
        }
        krate
    }

    fn text_of(&self, name: &str) -> String {
        read_text(&jspath::join(Style::native(), &[&self.dir, name])).unwrap_or_default()
    }

    /// Whether a test of the crate covers its file `source`, given below the crate's folder.
    pub fn covers(&self, source: &str) -> bool {
        HOLDS_TESTS.is_match(&self.text_of(source)) || is_covered_by(&self.files, source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(files: &[(&str, &str)], source: &str) -> bool {
        let dir = hook_core::testing::TempDir::new("push-coverage");
        files.iter().for_each(|(name, text)| drop(dir.write(name, text)));
        Crate::read(dir.path("")).covers(source)
    }

    #[test]
    fn a_source_is_covered_by_its_own_tests_a_file_beside_it_or_one_that_names_it() {
        assert!(covered(&[("src/wheel/sheet.rs", "#[cfg(test)]\nmod tests {}")], "src/wheel/sheet.rs"));
        for (test, text) in [
            ("src/wheel/sheet_tests.rs", ""),
            ("src/wheel/sheet/tests.rs", ""),
            ("src/other_tests.rs", "a sheet"),
            ("tests/t.rs", "use wheels::wheel::sheet::cut;"),
            ("tests/t/main.rs", "use wheels::{plate, sheet};"),
        ] {
            assert!(covered(&[("src/wheel/sheet.rs", ""), (test, text)], "src/wheel/sheet.rs"), "{test}: {text}");
        }
        for (test, text) in [("tests/t.rs", "use wheels::*; let sheet = 1;"), ("tests/common/mod.rs", "use wheels::sheet;"), ("src/lib.rs", "mod sheet;")] {
            assert!(!covered(&[("src/wheel/sheet.rs", ""), (test, text)], "src/wheel/sheet.rs"), "{test}: {text}");
        }
        assert!(covered(&[("src/wheel/mod.rs", ""), ("src/wheel/tests.rs", "")], "src/wheel/mod.rs"));
    }

    #[test]
    fn a_name_two_sources_share_goes_to_the_one_whose_path_the_test_names() {
        let named = |text| {
            let files = [("src/frame.rs", ""), ("src/car/frame.rs", ""), ("src/boat/frame.rs", ""), ("tests/t.rs", text)];
            ["src/frame.rs", "src/car/frame.rs", "src/boat/frame.rs"].map(|source| covered(&files, source))
        };
        assert_eq!(named("use x::car::frame;"), [true, true, false]);
        assert_eq!(named("use x::frame;"), [true, false, false]);
    }

    /// `KIT_FRAMEWORK=<checkout> cargo test -p hook-commit-gate --lib -- --ignored a_real_framework`: every source of every
    /// crate is judged as the checkout's own script judges it.
    #[test]
    #[ignore = "reads a real checkout"]
    fn a_real_framework_is_judged_as_its_own_script_does() {
        let root = std::env::var("KIT_FRAMEWORK").expect("KIT_FRAMEWORK names a checkout");
        let script = "const { deriveCovers, readCrateFiles } = await import('./scripts/gate/crate-map.mjs');
const { execFileSync } = await import('node:child_process');
const manifests = execFileSync('git', ['ls-files', 'rust/**/Cargo.toml'], { encoding: 'utf8' }).split('\\n').filter(Boolean);
for (const dir of manifests.map((file) => file.slice(0, -'/Cargo.toml'.length))) {
  const files = readCrateFiles(dir);
  const covers = deriveCovers(files);
  for (const file of Object.keys(files).filter((name) => name.startsWith('src/') && !/(^|\\/)tests\\.rs$|_tests\\.rs$/.test(name))) {
    if (!['src/lib.rs', 'src/main.rs'].includes(file)) console.log([dir, file, Boolean(covers[file])].join(' '));
  }
}";
        // The checkout's script compares itself with the first argument, so there is one.
        let told = std::process::Command::new("node").args(["--input-type=module", "-e", script, "none"]).current_dir(&root).output().expect("node runs");
        assert!(told.status.success(), "{}", String::from_utf8_lossy(&told.stderr));
        let told = String::from_utf8(told.stdout).expect("text");
        let mut crates: HashMap<&str, Crate> = HashMap::new();
        let differs: Vec<&str> = told
            .lines()
            .filter(|line| {
                let [dir, file, covered] = line.split(' ').collect::<Vec<_>>()[..] else { return true };
                crates.entry(dir).or_insert_with(|| Crate::read(format!("{root}/{dir}"))).covers(file).to_string() != covered
            })
            .collect();
        println!("{} sources, {} of them judged otherwise", told.lines().count(), differs.len());
        assert!(!told.is_empty() && differs.is_empty(), "{differs:#?}");
    }
}
