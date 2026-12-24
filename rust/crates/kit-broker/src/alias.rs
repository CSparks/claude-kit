//! Cargo aliases of a checkout (scripts/broker/alias.mjs). Rewriting a command around an alias is the daemon's and
//! stays JavaScript.

use std::path::Path;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_shell::js::SPACE_CLASS;
use regex::Regex;

fn pattern(source: &str) -> Regex {
    Regex::new(&source.replace("SPACE", SPACE_CLASS)).expect("fixed pattern")
}

static SECTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[SPACE]*\[([^\]]+)\]"));
static KEY_VALUE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^[SPACE]*([A-Za-z0-9_-]+)[SPACE]*=[SPACE]*([^\r\u{2028}\u{2029}]+?)[SPACE]*$"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r#""((?:[^"\\]|\\[^\n\r\u{2028}\u{2029}])*)""#));
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|[^SPACE]+"#));

pub type Aliases = Vec<(String, Vec<String>)>;

fn words(text: &str) -> Vec<String> {
    WORD.find_iter(text)
        .map(|found| {
            let word = found.as_str();
            let word = word.strip_prefix('"').unwrap_or(word);
            word.strip_suffix('"').unwrap_or(word).to_string()
        })
        .collect()
}

fn set(aliases: &mut Aliases, name: &str, value: Vec<String>) {
    match aliases.iter_mut().find(|(known, _)| known == name) {
        Some(entry) => entry.1 = value,
        None => aliases.push((name.to_string(), value)),
    }
}

fn parse(text: &str) -> Aliases {
    let mut out = Aliases::new();
    let mut in_alias = false;
    for line in text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)) {
        if let Some(section) = SECTION.captures(line) {
            in_alias = jstext::trim(&section[1]) == "alias";
            continue;
        }
        let Some(found) = in_alias.then(|| KEY_VALUE.captures(line)).flatten() else { continue };
        let value = &found[2];
        if let Some(rest) = value.strip_prefix('"') {
            let inner = rest.rfind('"').map_or("", |end| &rest[..end]);
            set(&mut out, &found[1], words(inner));
        } else if value.starts_with('[') {
            set(&mut out, &found[1], QUOTED.captures_iter(value).map(|item| item[1].to_string()).collect());
        }
    }
    out
}

/// The `[alias]` table of `<cwd>/.cargo/config.toml`, else of `.cargo/config`.
pub fn read_aliases(cwd: &str) -> Result<Aliases, String> {
    for name in ["config.toml", "config"] {
        let file = jspath::join(Style::native(), &[cwd, ".cargo", name]);
        if !Path::new(&file).exists() {
            continue;
        }
        let bytes = std::fs::read(&file).map_err(|error| format!("{file}: {error}"))?;
        return Ok(parse(&String::from_utf8_lossy(&bytes)));
    }
    Ok(Aliases::new())
}

fn unquoted_end(word: &str) -> &str {
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    word.strip_suffix(['"', '\'']).unwrap_or(word)
}

/// The directory cargo runs in: `cwd` after every `cd <dir>` ahead of the cargo token.
fn cargo_dir(toks: &[&str], cargo_at: usize, cwd: &str) -> String {
    let mut dir = cwd.to_string();
    for i in 0..cargo_at {
        if let (&"cd", Some(next)) = (&toks[i], toks.get(i + 1)) {
            dir = jspath::resolve(Style::native(), &dir, &[unquoted_end(next)]);
        }
    }
    dir
}

/// The nearest alias of each name from `dir` up.
fn alias_at(dir: &str, name: &str) -> Result<Option<Vec<String>>, String> {
    let style = Style::native();
    let mut at = dir.to_string();
    let mut found = None;
    loop {
        for (known, value) in read_aliases(&at)? {
            if known == name && found.is_none() {
                found = Some(value);
            }
        }
        let parent = jspath::dirname(style, &at);
        if parent == at {
            return Ok(found);
        }
        at = parent;
    }
}

/// The tokens `cargo <sub>` expands to in the checkout `cmd` runs in, `None` when `<sub>` is no alias.
pub fn alias_of(cmd: &str, cwd: &str) -> Result<Option<Vec<String>>, String> {
    let toks: Vec<&str> = jstext::trim(cmd).split(jstext::is_space).filter(|t| !t.is_empty()).collect();
    let Some(at) = toks.iter().position(|&t| t == "cargo") else { return Ok(None) };
    if cwd.is_empty() {
        return Ok(None);
    }
    alias_at(&cargo_dir(&toks, at, cwd), toks.get(at + 1).copied().unwrap_or("undefined"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    const CONFIG: &str = "[build]\njobs = 24\n\n[alias]\nt = \"nextest run --workspace --features fastdev\"\ne = [\"run\", \"-p\", \"editor\"]\n\n[env]\nX = \"1\"\n";

    #[test]
    fn string_and_array_aliases_come_from_the_alias_section_only() {
        let dir = Scratch::new("alias");
        dir.write(".cargo/config.toml", CONFIG);
        let found = read_aliases(&dir.root()).expect("read");
        assert_eq!(found[0], ("t".to_string(), ["nextest", "run", "--workspace", "--features", "fastdev"].map(String::from).to_vec()));
        assert_eq!(found[1].1, ["run", "-p", "editor"]);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn an_alias_is_found_after_a_cd_and_from_a_parent() {
        let dir = Scratch::new("alias-cd");
        dir.write("rust/.cargo/config.toml", "[alias]\nt = \"nextest run\"\n");
        dir.write("rust/crates/a/x", "");
        let nextest = Some(vec!["nextest".to_string(), "run".to_string()]);
        assert_eq!(alias_of("cd rust && cargo t -p a", &dir.root()).expect("read"), nextest);
        assert_eq!(alias_of("cargo t", &dir.path("rust/crates/a")).expect("read"), nextest);
        assert_eq!(alias_of("cargo t", &dir.root()).expect("read"), None);
        assert_eq!(alias_of("echo t", &dir.root()).expect("read"), None);
    }
}
