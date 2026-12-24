//! `git apply`, `git am` and `patch` write the files a diff names, and the diff text was authored outside Edit/Write, so
//! none of the write checks saw it. A write gate judges the files such a call names the way it judges a redirect.
//!
//! The targets come from the diff's own headers, read from the command itself and from every patch file it names
//! (operand, `< file`, or, when the applier reads a pipe, any path in the command); a file that cannot be read names
//! nothing. A call that only checks or reports writes nothing.

mod blind;

use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use kit_base::jspath::{resolve, Style};
use regex::Regex;

use super::{fancy, js_number, pattern};
use crate::command_lead::command_name;
use crate::git_subcommand::git_command;
use crate::hits::scan_types::{Hit, ScanContext};
use crate::hits::shell_write_scan::read_temp_script;
use crate::js::{self, SPACE_CLASS};
use crate::lead_command_walk::{lead_command_hits, Call, Lead};

pub use blind::applies_patch;

const PATH_WORD_LIMIT: usize = 32;
const DEV_NULL: &str = "/dev/null";
const GIT_APPLY_STRIP: f64 = 1.0;
const PATCH_STRIP: f64 = 0.0;
const GIT_REPORT_ONLY: [&str; 5] = ["--check", "--stat", "--numstat", "--summary", "--cached"];
const GIT_WRITES: [&str; 2] = ["--apply", "--index"];
const AM_PASSIVE: [&str; 4] = ["--show-current-patch", "--abort", "--quit", "--skip"];
const PATCH_REPORT_ONLY: [&str; 3] = ["--dry-run", "--check", "-C"];
const HEADER_TEXT_LIMIT: usize = 1 << 22;

static WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#""([^"]*)"|'([^']*)'|([^{SPACE_CLASS}"'|;&<>()]+)"#)));
static PATH_LIKE: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\\/]|\.[A-Za-z0-9]{1,6}$"));
static DIFF_GIT: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"diff --git ([^{s}\\'"]+) ([^{s}\\'"]+)"#))
});
static FILE_HEADER: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"(?:\+\+\+|---) ([^{SPACE_CLASS}\\'"]+)"#)));
static STDIN_REDIRECT: LazyLock<FancyRegex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    fancy(&format!(r#"(?<!<)<(?![<(])[{s}]*(?:"([^"]*)"|'([^']*)'|([^{s}"'|;&<>)]+))"#))
});
static PATCH_VALUE_SHORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[BdDFgioprVYz]$"));
static PATCH_VALUE_LONG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^--(?:directory|input|output|reject-file|prefix|suffix|basename-prefix|version-control|fuzz|strip)$")
});
static PATCH_STRIP_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:-p|--strip=)([0-9]+)$"));
static GIT_STRIP_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-p([0-9]+)$"));

fn unquote(text: &str) -> &str {
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

fn stripped_path(token: &str, strip: f64) -> String {
    if token == DEV_NULL {
        return String::new();
    }
    let parts: Vec<&str> = unquote(token).split('/').collect();
    let last = (parts.len() - 1) as f64;
    // `Array.slice`: NaN starts at zero, a negative start counts from the end.
    let start = if strip.is_nan() { 0.0 } else { strip.min(last).trunc() };
    let start = if start < 0.0 { (parts.len() as f64 + start).max(0.0) } else { start };
    parts[start as usize..].join("/")
}

/// The file paths the diff headers in `text` name, `strip` leading components removed.
pub fn patch_targets(text: &str, strip: f64) -> Vec<String> {
    let cut;
    let body = if text.len() <= HEADER_TEXT_LIMIT {
        text
    } else {
        cut = js::string(js::slice(&js::units(text), 0, HEADER_TEXT_LIMIT));
        &cut
    };
    let mut tokens: Vec<&str> = Vec::new();
    for found in DIFF_GIT.captures_iter(body) {
        tokens.extend([1, 2].into_iter().filter_map(|i| found.get(i)).map(|m| m.as_str()));
    }
    tokens.extend(FILE_HEADER.captures_iter(body).filter_map(|c| c.get(1)).map(|m| m.as_str()));
    let mut seen = std::collections::HashSet::new();
    let paths = tokens.into_iter().map(|t| stripped_path(t, strip));
    paths.filter(|p| !p.is_empty() && seen.insert(p.clone())).collect()
}

/// The text of a patch file: a temp script through the caller's reader, any other regular file straight from disk.
fn file_text(path: &str, ctx: &ScanContext) -> String {
    let name = unquote(path);
    let policy = ctx.options.policy;
    let temp = policy.read_script(name).unwrap_or_else(|| read_temp_script(name, &ctx.start_dir, ctx.options.env));
    if !temp.is_empty() {
        return temp;
    }
    let absolute = resolve(Style::native(), &ctx.start_dir, &[name]);
    let file = Path::new(&absolute);
    let fits = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= HEADER_TEXT_LIMIT as u64);
    let bytes = if fits { std::fs::read(file).ok() } else { None };
    bytes.map_or_else(String::new, |b| String::from_utf8_lossy(&b).into_owned())
}

/// The path-like words of the whole command, quoted spans kept whole: the files a piped producer may read.
fn path_words(raw: &str) -> Vec<&str> {
    WORD.captures_iter(raw)
        .filter_map(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
        .map(|m| m.as_str())
        .filter(|w| PATH_LIKE.is_match(w))
        .take(PATH_WORD_LIMIT)
        .collect()
}

fn redirect_source(text: &str) -> &str {
    let found = STDIN_REDIRECT.captures(text).ok().flatten();
    found.and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3))).map_or("", |m| m.as_str())
}

/// The command's text plus the text of every patch file it names.
fn patch_texts(operands: &[&str], text: &str, ctx: &ScanContext, reads_stdin: bool) -> String {
    let redirect = redirect_source(text);
    let mut files: Vec<&str> = operands.to_vec();
    if !redirect.is_empty() {
        files.push(redirect);
    } else if reads_stdin {
        files.extend(path_words(ctx.raw));
    }
    let texts: Vec<String> = files.iter().map(|p| file_text(p, ctx)).collect();
    format!("{}\n{}", ctx.raw, texts.join("\n"))
}

fn git_apply_targets(sub: &str, args: &[String], text: &str, ctx: &ScanContext) -> Vec<String> {
    let flags: Vec<&str> = args.iter().map(String::as_str).filter(|a| a.starts_with('-')).collect();
    let given = |set: &[&str]| flags.iter().any(|f| set.contains(f));
    if sub == "apply" && given(&GIT_REPORT_ONLY) && !given(&GIT_WRITES) {
        return Vec::new();
    }
    if sub == "am" && given(&AM_PASSIVE) {
        return Vec::new();
    }
    let strip = flags.iter().find_map(|f| GIT_STRIP_FLAG.captures(f)).and_then(|c| c.get(1));
    let strip = strip.map_or(GIT_APPLY_STRIP, |m| js_number(m.as_str()));
    let operands: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    patch_targets(&patch_texts(&operands, text, ctx, operands.is_empty()), strip)
}

fn patch_command_targets(args: &[String], text: &str, ctx: &ScanContext) -> Vec<String> {
    let mut positionals: Vec<&str> = Vec::new();
    let mut strip = PATCH_STRIP;
    let mut input = "";
    let mut output = "";
    let mut rest = args.iter().map(String::as_str);
    while let Some(a) = rest.next() {
        if PATCH_REPORT_ONLY.contains(&a) {
            return Vec::new();
        }
        if let Some(found) = PATCH_STRIP_FLAG.captures(a) {
            strip = js_number(&found[1]);
        } else if a == "-p" || a == "--strip" {
            strip = rest.next().map_or(f64::NAN, js_number);
        } else if a == "-i" || a == "--input" {
            input = rest.next().unwrap_or("");
        } else if a == "-o" || a == "--output" {
            output = rest.next().unwrap_or("");
        } else if PATCH_VALUE_SHORT.is_match(a) || PATCH_VALUE_LONG.is_match(a) {
            rest.next();
        } else if !a.starts_with('-') {
            positionals.push(a);
        }
    }
    if !output.is_empty() {
        return vec![unquote(output).to_string()];
    }
    if let Some(first) = positionals.first() {
        return vec![unquote(first).to_string()];
    }
    let named: Vec<&str> = [input].into_iter().filter(|i| !i.is_empty()).collect();
    patch_targets(&patch_texts(&named, text, ctx, input.is_empty()), strip)
}

fn is_applier(name: &str, rest: &[String]) -> bool {
    name.eq_ignore_ascii_case("patch")
        || (name.eq_ignore_ascii_case("git") && ["apply", "am"].contains(&git_command(rest).sub.as_str()))
}

struct Applier<'a, 'b>(&'a ScanContext<'b>);

impl Lead for Applier<'_, '_> {
    type Hit = Hit;

    fn is_lead(&self, name: &str, rest: &[String]) -> bool {
        is_applier(name, rest)
    }

    fn hits_of(&mut self, words: &[String], call: &Call) -> Vec<Hit> {
        let Some((applier, rest)) = words.split_first() else { return Vec::new() };
        let mut dir = String::new();
        let targets = if command_name(applier).eq_ignore_ascii_case("patch") {
            patch_command_targets(rest, call.text, self.0)
        } else {
            let git = git_command(rest);
            dir = git.dir;
            git_apply_targets(&git.sub, &git.args, call.text, self.0)
        };
        let placed = targets.into_iter().map(|p| if dir.is_empty() { p } else { format!("{dir}/{p}") });
        placed.filter_map(|p| self.0.options.policy.hit(&p)).collect()
    }
}

/// The hits of every applier in the segment `text`, found past wrappers and in commands the segment runs.
pub fn patch_apply_hits(text: &str, ctx: &ScanContext) -> Vec<Hit> {
    lead_command_hits(text, &ctx.options.shell, &mut Applier(ctx))
}
