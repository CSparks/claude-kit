//! PreToolUse (Write|Edit|NotebookEdit): the folder `.ai/config.yml` names as `legacy_dir` is not written, and no
//! write adds a manifest entry or import that points into it (the file half of hooks/legacy-freeze-gate.mjs and
//! hooks/lib/legacy-refs.mjs, KIT-T989). A shell write of the folder is named by hand-write-detect.

use std::sync::LazyLock;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_edit_rules::legacy::under_legacy;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::{adopted, git_root_of_file};
use kit_base::Env;
use kit_store::config::legacy_dir;
use kit_store::exclusions::{exclude_footer, path_excluded};
use regex::{Captures, Regex};

pub const CHECK: &dyn Check = &LegacyFreeze;

pub struct LegacyFreeze;

const ID: &str = "legacy-freeze";
const JS_EXT: [&str; 10] = ["js", "mjs", "cjs", "jsx", "ts", "tsx", "mts", "cts", "vue", "svelte"];
const PROSE_KEYS: [&str; 9] = ["name", "description", "repository", "homepage", "keywords", "author", "license", "bugs", "version"];

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r#""([^"\\\n]+)"|'([^'\\\n]+)'"#));
static SCRIPT_WORDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\s;&|<>()]+"));
static JS_SPECIFIER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?:\bfrom\s*|\bimport\s*\(?\s*|\brequire\s*\(\s*)(?:"([^"\n]+)"|'([^'\n]+)')"#));
static RUST_PATH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"#\[\s*path\s*=\s*"([^"\n]+)"|\binclude(?:_str|_bytes)?!\s*\(\s*"([^"\n]+)""#));
static DEP_PREFIX: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:file|link|path):"));
static TOML_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*([A-Za-z][\w-]*)\s*="));
static JSON_KEY: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^\s*"([^"]+)"\s*:"#));

fn first<'t>(found: &Captures<'t>) -> &'t str {
    found.get(1).or_else(|| found.get(2)).map_or("", |m| m.as_str())
}

/// `(line index, what)` of each line of `text` that points into the folder, by the shape the file's name gives it.
fn references(name: &str, lines: &[&str], hit: &dyn Fn(&str) -> bool) -> Vec<(usize, &'static str)> {
    let ext = name.rsplit_once('.').map_or(String::new(), |(stem, ext)| if stem.is_empty() { String::new() } else { ext.to_lowercase() });
    let patterned = |re: &Regex, what: &'static str| -> Vec<(usize, &'static str)> {
        lines.iter().enumerate().filter(|(_, line)| re.captures_iter(line).any(|c| hit(first(&c)))).map(|(i, _)| (i, what)).collect()
    };
    if name == "Cargo.toml" {
        let mut key = String::new();
        let mut found = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(named) = TOML_KEY.captures(line) {
                key = named[1].to_string();
            }
            if key != "exclude" && QUOTED.captures_iter(line).any(|c| hit(first(&c))) {
                found.push((i, "a Cargo path or workspace member"));
            }
        }
        found
    } else if name == "package.json" {
        let words = |line: &str| {
            let key = JSON_KEY.captures(line);
            if key.as_ref().is_some_and(|k| PROSE_KEYS.contains(&&k[1])) {
                return false;
            }
            let values = if key.is_some() { line.split_once(':').map_or("", |(_, v)| v) } else { line };
            QUOTED.captures_iter(values).any(|c| SCRIPT_WORDS.find_iter(&DEP_PREFIX.replace(first(&c), "")).any(|word| hit(word.as_str())))
        };
        lines.iter().enumerate().filter(|(_, line)| words(line)).map(|(i, _)| (i, "an npm script target, workspace or dependency")).collect()
    } else if JS_EXT.contains(&ext.as_str()) {
        patterned(&JS_SPECIFIER, "an import of legacy code")
    } else if ext == "rs" {
        patterned(&RUST_PATH, "a Rust path or include of legacy code")
    } else {
        Vec::new()
    }
}

/// The lines of `text`, a part or the whole of `file`, that point into the legacy folder `dir` and are not among `kept`:
/// (index, line, what it is).
pub fn new_references(root: &str, dir: &str, file: &str, text: &str, kept: &str, env: &Env) -> Vec<(usize, String, &'static str)> {
    let style = Style::native();
    let here = jspath::dirname(style, file);
    let hit = |path: &str| {
        under_legacy(root, dir, &jspath::resolve(style, &here, &[path]), env)
            || (!path.starts_with('.') && path.contains('/') && under_legacy(root, dir, path, env))
    };
    let lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let kept: Vec<&str> = kept.split('\n').map(str::trim).collect();
    let found = references(jspath::basename(style, file), &lines, &hit).into_iter().map(|(at, what)| (at, lines[at].trim(), what));
    found.filter(|(_, line, _)| !kept.contains(line)).map(|(at, line, what)| (at, line.to_string(), what)).collect()
}

/// The 1-based line an Edit's replacement starts at in the file as it stands; 1 for a whole-file write.
fn first_line(file: &str, old: Option<&str>) -> usize {
    let Some(old) = old else { return 1 };
    let current = std::fs::read(file).map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n")).unwrap_or_default();
    current.find(&old.replace("\r\n", "\n")).map_or(1, |at| current[..at].split('\n').count())
}

fn refusal(headline: &str, lines: &[String], transcript: &str) -> String {
    let listed: Vec<String> = lines.iter().map(|l| format!("  {l}")).collect();
    format!(
        "\nBLOCKED: {headline} ({ID}, KIT-T989).\n{}\n\nRetired code stays for reference: read it, never edit, stage or reference it. Move more code in with\n`git mv <src> legacy/<name>`. A change to behaviour is written OUTSIDE legacy/, in the replacement module.\n{}",
        listed.join("\n"),
        exclude_footer(ID, transcript)
    )
}

impl Check for LegacyFreeze {
    fn name(&self) -> &'static str {
        "legacy-freeze-gate"
    }

    fn check_id(&self) -> &'static str {
        ID
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        let input = call.payload.tool_input();
        let text = |key: &str| input.get(key).and_then(|v| v.as_str());
        let Some(file) = ["file_path", "notebook_path", "path"].iter().find_map(|key| text(key).filter(|v| !v.is_empty())) else {
            return Ok(Answer::pass());
        };
        if !is_local(&jspath::resolve(Style::native(), &call.cwd, &[file]), Style::native()) {
            return Ok(Answer::pass());
        }
        let env = &call.env;
        let root = git_root_of_file(file, env);
        let dir = if adopted(&root) { legacy_dir(&root) } else { String::new() };
        if dir.is_empty() || path_excluded(&root, ID, file) {
            return Ok(Answer::pass());
        }
        if under_legacy(&root, &dir, file, env) {
            let lines = [format!("{dir}/ is the legacy_dir of this repo"), file.to_string()];
            return Ok(Answer::refuse(refusal("legacy/ is frozen: this file must not be written", &lines, &call.transcript())));
        }
        let written = text("content").or_else(|| text("new_string")).or_else(|| text("new_source")).unwrap_or("");
        let found = new_references(&root, &dir, file, written, text("old_string").unwrap_or(""), env);
        if found.is_empty() {
            return Ok(Answer::pass());
        }
        let start = first_line(file, text("old_string"));
        let lines: Vec<String> = found.into_iter().map(|(at, line, what)| format!("{file}:{}  {line}  ({what})", start + at)).collect();
        Ok(Answer::refuse(refusal("this write references legacy code", &lines, &call.transcript())))
    }
}
