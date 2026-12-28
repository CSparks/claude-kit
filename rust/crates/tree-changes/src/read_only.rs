//! Whether a shell line is proven to read only, with builds and kit verbs allowed beside the reads (KIT-D239).
//! Stricter than [`crate::leads`], which asks only whether source can change: here a redirect, `tee` or a reader with
//! a writing option counts as a write, and what cannot be told counts too.

use std::sync::LazyLock;

use hook_core::Call;
use kit_shell::shell_lexer_rules::reason;
use regex::Regex;

use crate::leads::{kind_of, lead_of, segment_kind, target_kind, Kind, Place};
use crate::segments::{segments, Segment, LITERAL};

/// Folders whose files are a run's own output.
const OUTPUT_FOLDERS: &[&str] = &["scratchpad", "target", "temp", "tmp"];
/// Variables that make a reader run a program.
const RUNNING_VARIABLES: &[&str] = &["BASH_ENV", "GIT_", "LD_PRELOAD", "LESSCLOSE", "LESSOPEN"];
/// Their operands are commands.
const RUNS_OPERANDS: &[&str] = &["tee", "trap", "xargs"];
/// `git branch` options that only list.
const BRANCH_LISTS: &[&str] = &["-a", "-r", "-v", "-vv", "--all", "--list", "--remotes", "--show-current", "--verbose"];
const GIT_WRITES: &[&str] = &["--ext-diff", "--open-files-in-pager", "--output", "--textconv", "-O"];
/// Settings `git -c` could make run a program.
const GIT_RUNS: &[&str] = &["alias.", "command", "external", "fsmonitor", "hook", "pager", "textconv"];

static SED_SHORT_FLAGS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[nErsuz]+$"));
static SED_PRINTS: LazyLock<Regex> = LazyLock::new(|| {
    let address = r"(?:[0-9]+|\$|/(?:\\.|[^/\\])*/)";
    let replaced = r"s(?:/(?:\\.|[^/\\])*/(?:\\.|[^/\\])*/|\|(?:\\.|[^|\\])*\|(?:\\.|[^|\\])*\||#(?:\\.|[^#\\])*#(?:\\.|[^#\\])*#)[gpiI0-9]*";
    pattern(&format!(r"^\s*(?:(?:{address}(?:\s*,\s*\+?{address})?)?\s*!?\s*(?:[pdqn=]|{replaced}))?\s*$"))
});
static SHELL_VALUE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$[A-Za-z_0-9{(@*]"));
static AWK_WRITES: LazyLock<Regex> = LazyLock::new(|| pattern(r"\||system|printf?\b[^;}\n]*>"));
static POWERSHELL_HIDES: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\{|::|@['"]|\.[A-Za-z_]\w*\(|(?:^|[^&>])&(?:[^&>]|$)"#));

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a fixed pattern")
}

/// [`only_reads`] of the shell command of one call.
pub fn call_only_reads(call: &Call) -> bool {
    let home = call.env.home_dir();
    let place = Place { dir: &call.cwd, kit_root: &call.kit_root, home: &home };
    only_reads(call.payload.command(), call.payload.tool_name() == "PowerShell", place)
}

pub fn only_reads(command: &str, powershell: bool, place: Place) -> bool {
    let shell = if powershell { "powershell" } else { "bash" };
    let parsed = kit_shell::shell_segments::segments(command, shell);
    let unclosed = parsed.ambiguity.as_ref().is_some_and(|found| [reason::UNCLOSED, reason::UNCLOSED_SUBSTITUTION].contains(&found.reason));
    !command.trim().is_empty()
        && !unclosed
        && !(powershell && POWERSHELL_HIDES.is_match(command))
        && !RUNNING_VARIABLES.iter().any(|name| command.contains(name))
        && kind_of(command, powershell, place).0 <= Kind::Builder
        && segments(command, powershell).iter().all(|segment| proven(segment, powershell, place))
}

/// One command of the line writes no file but a build's own log, and its reader is given nothing that writes.
fn proven(segment: &Segment, powershell: bool, place: Place) -> bool {
    let bare = Segment { targets: Vec::new(), ..segment.clone() };
    // A redirect with no command of its own is a subshell's: what the commands inside wrote.
    let Some((lead, args)) = lead_of(&segment.words) else { return segment.targets.iter().all(|target| discards(target) || is_output(target)) };
    let builds = segment_kind(&bare, powershell, place).0 == Kind::Builder;
    let written = segment.targets.iter().all(|target| discards(target) || (builds && is_output(target)));
    written && !RUNS_OPERANDS.contains(&lead.as_str()) && reads_with(&lead, args)
}

fn discards(target: &str) -> bool {
    target_kind(target) == Kind::Reader
}

/// A log under a build's or a run's own folder.
fn is_output(target: &str) -> bool {
    let path = target.replace('\\', "/").to_lowercase();
    target_kind(target) == Kind::Builder && path.split('/').any(|part| OUTPUT_FOLDERS.contains(&part))
}

/// The arguments of `lead` leave every file as it was.
fn reads_with(lead: &str, args: &[String]) -> bool {
    let given = |wanted: &[&str]| args.iter().any(|arg| wanted.iter().any(|one| arg == one));
    let starts = |wanted: &[&str]| args.iter().any(|arg| wanted.iter().any(|one| arg.starts_with(one)));
    let short = |letter: char| args.iter().any(|arg| arg.starts_with('-') && !arg.starts_with("--") && arg.contains(letter));
    let operands = || args.iter().filter(|arg| !arg.starts_with('-')).count();
    match lead {
        "sed" => sed_prints(args),
        "awk" | "gawk" | "mawk" | "nawk" => awk_reads(args),
        "git" => git_reads(args),
        "find" => !given(&["-fls", "-fprintf", "-okdir"]),
        "sort" => !short('o') && !starts(&["--compress-program", "--output"]),
        "uniq" => operands() <= 1,
        "xxd" => !short('r') && operands() <= 1,
        "tree" => !short('o'),
        "file" => !short('C') && !given(&["--compile"]),
        "date" => !short('s') && !starts(&["--set"]),
        "less" => !short('o') && !short('O') && !starts(&["--log-file"]),
        "rg" | "ag" | "ack" => !starts(&["--hostname-bin", "--pager", "--pre"]),
        _ => true,
    }
}

/// Every script of the call only prints, deletes from the output or substitutes into it.
fn sed_prints(args: &[String]) -> bool {
    let (mut scripts, mut named) = (Vec::new(), false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "-e" {
            named = true;
            scripts.extend(rest.next());
        } else if arg.starts_with('-') {
            if !(SED_SHORT_FLAGS.is_match(arg) || matches!(arg.as_str(), "--quiet" | "--regexp-extended" | "--silent")) {
                return false;
            }
        } else if !named && scripts.is_empty() {
            scripts.push(arg);
        }
    }
    scripts.iter().all(|script| {
        !SHELL_VALUE.is_match(script) && script.replace(LITERAL, "$").split([';', '\n']).all(|statement| SED_PRINTS.is_match(statement))
    })
}

fn awk_reads(args: &[String]) -> bool {
    let unread = ["--exec", "--file", "--include", "--load", "--source", "-E", "-d", "-e", "-f", "-i", "-l", "-o", "-p"];
    !args.iter().any(|arg| unread.iter().any(|flag| arg.starts_with(flag))) && !args.iter().any(|arg| AWK_WRITES.is_match(&arg.replace("||", " ")))
}

fn git_reads(args: &[String]) -> bool {
    if args.iter().any(|arg| GIT_WRITES.iter().any(|flag| arg.starts_with(flag))) {
        return false;
    }
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "-c" => {
                let setting = rest.next().map(|value| value.to_lowercase()).unwrap_or_default();
                if GIT_RUNS.iter().any(|word| setting.split('=').next().unwrap_or("").contains(word)) {
                    return false;
                }
            }
            "-C" | "--git-dir" | "--work-tree" => {
                rest.next();
            }
            "branch" => return rest.all(|option| BRANCH_LISTS.contains(&option.as_str())),
            word if !word.starts_with('-') => break,
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: Place = Place { dir: "/kit", kit_root: "", home: "" };

    #[test]
    fn a_read_or_a_build_beside_it_is_proven() {
        for command in [
            "tail -n 5 a.log",
            "sed -n '/a/,/b/p;$p' f",
            "sed -E 's|a(b)|\\1|g' f",
            "awk 'NR==1 || NR>5' f",
            "git -C x -c core.quotepath=off log --oneline",
            "cargo test > target/t.log 2>&1; grep FAIL target/t.log",
            "(time cargo build) > target/build.log 2>&1; tail -5 target/build.log",
            "git add a && git commit -m x; git branch -vv",
        ] {
            assert!(only_reads(command, false, PLACE), "{command}");
        }
    }

    #[test]
    fn a_write_or_what_cannot_be_told_is_not() {
        for command in [
            "",
            "sed -n 'w out' f",
            "sed -n '1e rm x' f",
            "sed -n \"$p\" f",
            "cat a > /tmp/out.txt",
            "cat a | tee /tmp/out.log",
            "cargo test > src/t.log; cat a",
            "(cat a) > hits.txt",
            "awk 'BEGIN{system(\"rm x\")}' f",
            "awk -i inplace '{print}' f",
            "uniq a b",
            "git log --output=x",
            "git -c core.pager='rm x' log",
            "git branch -D x",
            "find . -fprintf out x",
            "echo \"abc",
        ] {
            assert!(!only_reads(command, false, PLACE), "{command}");
        }
    }
}
