//! `git apply`, `git am` and `patch` write the files a diff names, and the diff text was authored outside Edit/Write, so
//! none of the write checks saw it. A write gate judges the files such a call names the way it judges a redirect.
//!
//! Only what agents write is read: the accepted options, a patch from a named file, `< file` or a heredoc on the
//! applier's own segment, in git's unified format. Everything else is an unread hit naming the reason. A call that only
//! checks or reports writes nothing.

mod blind;
mod headers;
mod options;

use std::path::Path;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;
use kit_base::jspath::{is_absolute, resolve, Style};

use self::headers::{read_patch, PATCH_TEXT_LIMIT};
use self::options::{parse, Line, AM, APPLY, PATCH};
use super::code_fed_hits::{span_of, unread_hit};
use super::{fancy, js_number};
use crate::command_lead::command_name;
use crate::git_subcommand::git_command;
use crate::hits::scan_types::{Ambiguous, Hit, ScanContext};
use crate::inert::heredoc_split::split_heredocs;
use crate::inert::shell_variables::expand_variables;
use crate::js::SPACE_CLASS;
use crate::lead_command_walk::{lead_command_hits, Call, Lead};
use crate::shell_segments::{to_path, unquote_spans};
use crate::temp_variables::expand_temp_variable;

pub use blind::applies_patch;

const STDIN_NAME: &str = "-";
const HEREDOC_MARK: &str = "<<";
const GIT_APPLY_STRIP: f64 = 1.0;
const PATCH_STRIP: f64 = 0.0;
const GIT_REPORT_ONLY: [&str; 5] = ["check", "stat", "numstat", "summary", "cached"];
const GIT_WRITES: [&str; 2] = ["apply", "index"];
const AM_PASSIVE: [&str; 6] = ["show-current-patch", "abort", "quit", "skip", "continue", "resolved"];
const PATCH_REPORT_ONLY: &str = "dry-run";
const UNKNOWN_OPTION: &str = "a patch call with an option that is not on the accepted list";
const UNREAD_FILE: &str = "a patch file that cannot be read";
const UNREAD_INPUT: &str = "a patch on standard input that is no file and no heredoc";
const UNREAD_FORMAT: &str = "a patch that is not a plain git unified diff";
const NO_TARGET: &str = "a patch that names no file";

static STDIN_REDIRECT: LazyLock<FancyRegex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    fancy(&format!(r#"(?<!<)<(?![<(])[{s}]*(?:"([^"]*)"|'([^']*)'|([^{s}"'|;&<>)]+))"#))
});

/// What one applier call writes: the paths it names, and why any of it could not be read.
#[derive(Default)]
struct Writes {
    targets: Vec<String>,
    refused: Vec<(&'static str, String)>,
}

/// The patch of one call: `dir` is where the tool moves to before it opens the files it is given.
struct Source<'a, 'b> {
    ctx: &'a ScanContext<'b>,
    dir: String,
    mail: bool,
    strip: f64,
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
        let fits = std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() <= PATCH_TEXT_LIMIT as u64);
        let bytes = fits.then(|| std::fs::read(file).ok()).flatten()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn file(&self, dir: &str, name: &str, writes: &mut Writes) {
        match self.text(&self.resolved(dir, name)) {
            Some(text) => self.patch(&text, name, writes),
            None => writes.refused.push((UNREAD_FILE, name.to_string())),
        }
    }

    fn patch(&self, text: &str, from: &str, writes: &mut Writes) {
        if text.trim().is_empty() {
            return;
        }
        match read_patch(text, self.mail) {
            Ok(names) => {
                let targets: Vec<String> = names.iter().map(|n| n.stripped(self.strip)).collect();
                if targets.iter().all(String::is_empty) {
                    writes.refused.push((NO_TARGET, from.to_string()));
                }
                for target in targets {
                    if !target.is_empty() && !writes.targets.contains(&target) {
                        writes.targets.push(target);
                    }
                }
            }
            Err(line) => writes.refused.push((UNREAD_FORMAT, format!("{from} line {line}"))),
        }
    }

    /// What the applier reads from standard input: the file its segment redirects, else the command's heredocs.
    fn input(&self, segment: &str, writes: &mut Writes) {
        let redirect = redirect_source(segment);
        if !redirect.is_empty() {
            // The shell opens a redirect before the tool moves anywhere.
            return self.file("", redirect, writes);
        }
        let split = segment.contains(HEREDOC_MARK).then(|| split_heredocs(self.ctx.raw, &self.ctx.options.shell));
        let bodies = split.flatten().map_or_else(Vec::new, |s| s.heredocs);
        if bodies.is_empty() {
            writes.refused.push((UNREAD_INPUT, String::new()));
        }
        for heredoc in bodies {
            self.patch(&heredoc.body, "heredoc", writes);
        }
    }

    /// The named files, and standard input when `stdin`.
    fn read(&self, named: &[String], stdin: bool, segment: &str, writes: &mut Writes) {
        for name in named.iter().filter(|n| *n != STDIN_NAME) {
            self.file(&self.dir, name, writes);
        }
        if stdin {
            self.input(segment, writes);
        }
    }
}

fn redirect_source(text: &str) -> &str {
    let found = STDIN_REDIRECT.captures(text).ok().flatten();
    found.and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3))).map_or("", |m| m.as_str())
}

/// No operand, or a `-` among them, means standard input.
fn reads_stdin(named: &[String]) -> bool {
    named.is_empty() || named.iter().any(|n| n == STDIN_NAME)
}

fn under(dir: &str, path: String) -> String {
    if dir.is_empty() || is_absolute(Style::native(), &path) { path } else { format!("{dir}/{path}") }
}

fn strip_of(line: &Line, default: f64) -> f64 {
    line.last("strip").map_or(default, js_number)
}

fn git_writes(sub: &str, args: &[String], git_dir: &str, segment: &str, ctx: &ScanContext) -> Writes {
    let mail = sub == "am";
    let line = parse(args, if mail { &AM } else { &APPLY });
    let given = |set: &[&str]| set.iter().any(|f| line.has(f) || line.last(f).is_some());
    let mut writes = Writes::default();
    if let Some(unknown) = &line.unknown {
        writes.refused.push((UNKNOWN_OPTION, unknown.clone()));
        return writes;
    }
    if (mail && given(&AM_PASSIVE)) || (!mail && given(&GIT_REPORT_ONLY) && !given(&GIT_WRITES)) {
        return writes;
    }
    let source = Source { ctx, dir: git_dir.to_string(), mail, strip: strip_of(&line, GIT_APPLY_STRIP) };
    source.read(&line.operands, reads_stdin(&line.operands), segment, &mut writes);
    let directory = line.last("directory").unwrap_or("");
    writes.targets = writes.targets.into_iter().map(|p| under(git_dir, under(directory, p))).collect();
    writes
}

fn patch_writes(args: &[String], segment: &str, ctx: &ScanContext) -> Writes {
    let line = parse(args, &PATCH);
    let mut writes = Writes::default();
    if let Some(unknown) = &line.unknown {
        writes.refused.push((UNKNOWN_OPTION, unknown.clone()));
        return writes;
    }
    if line.has(PATCH_REPORT_ONLY) {
        return writes;
    }
    let dir = line.all("directory").fold(String::new(), |dir, next| under(&dir, unquote_spans(next)));
    let output = line.last("output").filter(|o| !o.is_empty());
    if let Some(target) = output.or_else(|| line.operands.first().map(String::as_str)) {
        writes.targets.push(unquote_spans(target));
    } else {
        let input: Vec<String> = line.all("input").map(str::to_string).collect();
        let source = Source { ctx, dir: dir.clone(), mail: false, strip: strip_of(&line, PATCH_STRIP) };
        source.read(&input, reads_stdin(&input), segment, &mut writes);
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
