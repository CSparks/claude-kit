//! `git apply`, `git am` and `patch` write the files a diff names, and the diff text was authored outside Edit/Write, so
//! none of the write checks saw it. A write gate judges the files such a call names the way it judges a redirect.
//!
//! The targets come from the diff's own headers, read from the command itself and from every patch file it names
//! (operand, `< file`, or, when the applier reads a pipe, any path in the command). A named patch file that cannot be
//! read, an option the reader does not know and an unreadable header are each a hit. A call that only checks or reports
//! writes nothing.

mod blind;
mod headers;
mod options;

use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use kit_base::jspath::{is_absolute, resolve, Style};
use regex::Regex;

use self::headers::{read_headers, HEADER_TEXT_LIMIT};
use self::options::{parse, Line, GIT, PATCH};
use super::code_fed_hits::{span_of, unread_hit};
use super::{fancy, js_number, pattern};
use crate::command_lead::command_name;
use crate::git_subcommand::git_command;
use crate::hits::scan_types::{Ambiguous, Hit, ScanContext};
use crate::inert::shell_variables::expand_variables;
use crate::js::SPACE_CLASS;
use crate::lead_command_walk::{lead_command_hits, Call, Lead};
use crate::shell_segments::{to_path, unquote_spans};
use crate::temp_variables::expand_temp_variable;

pub use blind::applies_patch;

const PATH_WORD_LIMIT: usize = 32;
const STDIN_NAME: &str = "-";
const GIT_APPLY_STRIP: f64 = 1.0;
const PATCH_STRIP: f64 = 0.0;
const GIT_REPORT_ONLY: [&str; 5] = ["check", "stat", "numstat", "summary", "cached"];
const GIT_WRITES: [&str; 2] = ["apply", "index"];
const AM_PASSIVE: [&str; 4] = ["show-current-patch", "abort", "quit", "skip"];
const PATCH_REPORT_ONLY: [&str; 2] = ["dry-run", "check"];
const UNKNOWN_OPTION: &str = "a patch call with an option that cannot be read";
const UNREAD_FILE: &str = "a patch file that cannot be read";
const UNREAD_HEADER: &str = "a patch whose headers cannot be read";

static WORD: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#""([^"]*)"|'([^']*)'|([^{SPACE_CLASS}"'|;&<>()]+)"#)));
static PATH_LIKE: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\\/]|\.[A-Za-z0-9]{1,6}$"));
static STDIN_REDIRECT: LazyLock<FancyRegex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    fancy(&format!(r#"(?<!<)<(?![<(])[{s}]*(?:"([^"]*)"|'([^']*)'|([^{s}"'|;&<>)]+))"#))
});

/// The file paths the diff headers in `text` name, `strip` leading components removed.
pub fn patch_targets(text: &str, strip: f64) -> Vec<String> {
    read_headers(text, strip).targets
}

/// What one applier call writes: the paths it names, and why any of it could not be read.
#[derive(Default)]
struct Writes {
    targets: Vec<String>,
    refused: Vec<(&'static str, String)>,
}

/// The patch files of one call: `dir` is where the tool moves to before it opens the files it is given.
struct Source<'a, 'b> {
    ctx: &'a ScanContext<'b>,
    dir: String,
}

impl Source<'_, '_> {
    fn resolved(&self, dir: &str, name: &str) -> String {
        let (shell, env) = (self.ctx.options.shell.as_str(), self.ctx.options.env);
        let name = expand_variables(&unquote_spans(name), Some(&self.ctx.vars), shell);
        let name = expand_temp_variable(&name, self.ctx.raw, shell, env);
        resolve(Style::native(), &self.ctx.options.cwd, &[&to_path(dir, env), &to_path(&name, env)])
    }

    /// The text of the patch file at `path`; `None` when it is missing, unreadable or over the size limit.
    fn text(&self, path: &str) -> Option<String> {
        if let Some(text) = self.ctx.options.policy.read_script(path).filter(|t| !t.is_empty()) {
            return Some(text);
        }
        let file = Path::new(path);
        let fits = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= HEADER_TEXT_LIMIT as u64);
        let bytes = fits.then(|| std::fs::read(file).ok()).flatten()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The targets the command's own headers and every patch file it reads name.
    fn headers(&self, named: &[String], text: &str, stdin: bool, strip: f64, writes: &mut Writes) {
        let mut texts = vec![self.ctx.raw.to_string()];
        let redirect = redirect_source(text);
        let given = named.iter().filter(|n| *n != STDIN_NAME).map(|n| (n.as_str(), self.dir.as_str()));
        // The shell opens a redirect before the tool moves anywhere.
        for (name, dir) in given.chain((!redirect.is_empty()).then_some((redirect, ""))) {
            match self.text(&self.resolved(dir, name)) {
                Some(found) => texts.push(found),
                None => writes.refused.push((UNREAD_FILE, name.to_string())),
            }
        }
        if redirect.is_empty() && stdin {
            for word in path_words(self.ctx.raw) {
                let path = self.resolved(&self.dir, word);
                match self.text(&path) {
                    Some(found) => texts.push(found),
                    None if Path::new(&path).is_file() => writes.refused.push((UNREAD_FILE, word.to_string())),
                    None => {}
                }
            }
        }
        for found in texts.iter().map(|t| read_headers(t, strip)) {
            if found.unreadable {
                writes.refused.push((UNREAD_HEADER, String::new()));
            }
            writes.targets.extend(found.targets.into_iter().filter(|t| !writes.targets.contains(t)).collect::<Vec<_>>());
        }
    }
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

fn under(dir: &str, path: String) -> String {
    if dir.is_empty() || is_absolute(Style::native(), &path) { path } else { format!("{dir}/{path}") }
}

fn strip_of(line: &Line, default: f64) -> f64 {
    line.last("strip").map_or(default, js_number)
}

fn git_writes(sub: &str, args: &[String], git_dir: &str, text: &str, ctx: &ScanContext) -> Writes {
    let line = parse(args, &GIT);
    let given = |set: &[&str]| set.iter().any(|f| line.has_exact(f));
    let writing = GIT_WRITES.iter().any(|f| line.has(f));
    let mut writes = Writes::default();
    if let Some(unknown) = line.unknown.as_ref().filter(|_| sub == "apply") {
        writes.refused.push((UNKNOWN_OPTION, unknown.clone()));
    } else if (sub == "apply" && given(&GIT_REPORT_ONLY) && !writing) || (sub == "am" && given(&AM_PASSIVE)) {
        return writes;
    }
    let stdin = line.operands.iter().all(|o| o == STDIN_NAME);
    let source = Source { ctx, dir: git_dir.to_string() };
    source.headers(&line.operands, text, stdin, strip_of(&line, GIT_APPLY_STRIP), &mut writes);
    let directory = line.last("directory").unwrap_or("");
    writes.targets = writes.targets.into_iter().map(|p| under(git_dir, under(directory, p))).collect();
    writes
}

fn patch_writes(args: &[String], text: &str, ctx: &ScanContext) -> Writes {
    let line = parse(args, &PATCH);
    let mut writes = Writes::default();
    if let Some(unknown) = &line.unknown {
        writes.refused.push((UNKNOWN_OPTION, unknown.clone()));
    } else if PATCH_REPORT_ONLY.iter().any(|f| line.has_exact(f)) {
        return writes;
    }
    let dir = line.all("directory").fold(String::new(), |dir, next| under(&dir, unquote_spans(next)));
    let output = line.last("output").filter(|o| !o.is_empty());
    if let Some(target) = output.or_else(|| line.operands.first().map(String::as_str)) {
        writes.targets.push(unquote_spans(target));
    } else {
        let input: Vec<String> = line.all("input").map(str::to_string).collect();
        let stdin = input.iter().all(|i| i == STDIN_NAME);
        let source = Source { ctx, dir: dir.clone() };
        source.headers(&input, text, stdin, strip_of(&line, PATCH_STRIP), &mut writes);
    }
    writes.targets = writes.targets.into_iter().map(|p| under(&dir, p)).collect();
    writes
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
        let writes = if command_name(applier).eq_ignore_ascii_case("patch") {
            patch_writes(rest, call.text, self.0)
        } else {
            let git = git_command(rest);
            git_writes(&git.sub, &git.args, &git.dir, call.text, self.0)
        };
        let policy = self.0.options.policy;
        let mut hits: Vec<Hit> = writes.targets.iter().filter_map(|p| policy.hit(p)).collect();
        hits.extend(writes.refused.into_iter().map(|(reason, trigger)| {
            let unread = Ambiguous { reason: reason.to_string(), at: 0, span: span_of(call.text), trigger };
            unread_hit(policy, &unread)
        }));
        hits.retain(|hit| !hit.is_null());
        hits
    }
}

/// The hits of every applier in the segment `text`, found past wrappers and in commands the segment runs.
pub fn patch_apply_hits(text: &str, ctx: &ScanContext) -> Vec<Hit> {
    lead_command_hits(text, &ctx.options.shell, &mut Applier(ctx))
}
