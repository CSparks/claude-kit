//! What a shell line can do to a repo, told from the first word of each of its commands. A word on none of these lists is
//! [`Kind::Unlisted`]: the call is compared, and blamed only for a source file that did change.

use std::path::Path;

use kit_base::jspath::{self, Style};

use crate::segments::{segments, Segment, COMPUTED, LITERAL};
use crate::variables::{assigned, Variables, FOLDERS};

/// The kind of a line is the highest one of its commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Leaves the tree alone.
    Reader,
    /// Writes its own output: a build, a test run, a kit verb.
    Builder,
    /// A tool whose job is to rewrite source: git, a formatter, a generator, a script runner of the project.
    Rewriter,
    Unlisted,
}

const READERS: &[&str] = &[
    "[", "[[", "awk", "basename", "break", "case", "cat", "cd", "cmp", "column", "comm", "continue", "cut", "cygpath", "date", "declare", "df",
    "diff", "dir", "dirname", "done", "du", "echo", "egrep", "esac", "exit", "export", "false", "fgrep", "fi", "file", "for", "free",
    "grep", "head", "hostname", "id", "jq", "less", "local", "ls", "lsof", "md5sum", "mkdir", "mktemp", "netstat", "nproc", "nvidia-smi", "od", "ping", "popd",
    "printenv", "printf", "ps", "pushd", "pwd", "q", "read", "readlink", "realpath", "return", "rg", "seq", "set", "sha1sum",
    "sha256sum", "shift", "shopt", "sleep", "sort", "stat", "strings", "tac", "tail", "tasklist", "test", "tr", "trap", "tree", "true",
    "type", "uname", "uniq", "unset", "wait", "wc", "where", "which", "whoami", "xxd",
    // PowerShell
    "%", "?", "compare-object", "convertfrom-json", "convertto-json", "foreach", "foreach-object", "join-path", "out-null",
    "out-string", "resolve-path", "set-location", "split-path", "start-sleep", "test-path", "write-host", "write-output",
];
const READER_PREFIXES: &[&str] = &["format-", "get-", "measure-", "select-", "sort-", "where-"];
const BUILDERS: &[&str] = &[
    "adb", "cl", "cmake", "ctest", "docker", "docker-compose", "dumpbin", "gcc", "g++", "clang", "clang++", "gh", "ipconfig", "jest",
    "javac", "kill", "make", "msbuild", "mvn", "mypy", "ninja", "pip", "pkill", "playwright", "pytest", "rustc", "rustup", "ssh",
    "start-process", "stop-process", "taskkill", "tsc", "vite", "vitest", "wrangler",
];
const REWRITERS: &[&str] = &[
    "biome", "black", "bun", "bunx", "clang-format", "dart", "dotnet", "dprint", "eslint", "go", "gofmt", "gradle", "gradlew", "isort",
    "npm", "npx", "pnpm", "prettier", "ruff", "rustfmt", "shfmt", "stylua", "taplo", "wasm-bindgen", "yarn",
];
/// Kit commands that put source in place; every other one writes the work store or its own output.
const KIT_REWRITERS: &[&str] = &["init-project", "land-patch", "move-lines", "restore-tree", "runtime-publish"];
/// Words before the command they run.
const WRAPPERS: &[&str] = &["!", "{", "command", "do", "elif", "else", "env", "if", "nohup", "sudo", "then", "time", "timeout", "until", "while"];
const GIT_READERS: &[&str] = &[
    "blame", "cat-file", "check-ignore", "config", "count-objects", "describe", "diff", "diff-tree", "fetch", "for-each-ref", "grep",
    "log", "ls-files", "ls-remote", "ls-tree", "merge-base", "name-rev", "push", "reflog", "remote", "rev-list", "rev-parse",
    "shortlog", "show", "show-ref", "status", "tag", "var", "version",
];
const GIT_BUILDERS: &[&str] = &["add", "branch", "commit", "gc", "notes"];
/// These put in text a check has not read.
const GIT_PATCHERS: &[&str] = &["am", "apply"];
const GIT_VALUE_FLAGS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree"];
const CARGO_REWRITERS: &[&str] = &["add", "fix", "fmt", "init", "new", "remove"];
const FIND_ACTIONS: &[&str] = &["-delete", "-exec", "-execdir", "-fprint", "-ok"];
/// Commands that set a variable.
const SETTERS: &[&str] = &[
    ".", "declare", "eval", "export", "for", "foreach", "getopts", "let", "local", "mapfile", "read", "readarray", "readonly", "select",
    "source", "typeset", "unset",
];
const PWSH_SETTERS: &[&str] = &["new-item", "new-variable", "ni", "nv", "set", "set-item", "set-variable", "si", "sv"];
/// The kit's scripts that run no command their caller gives.
const TRUSTED_SCRIPTS: &[&str] = &[
    "scripts/broker/build-status.mjs", "scripts/cap.mjs", "scripts/gate-strictness.mjs", "scripts/q.mjs", "scripts/rem.mjs", "scripts/t.mjs",
];
/// Node's own options a trusted call may carry: none loads other code.
const NODE_OPTIONS: &[&str] = &["--no-warnings", "--test", "--version", "-v"];
/// Variables that make node or a kit script load or run what they name.
const LOADING_VARIABLES: &[&str] = &["NODE_OPTIONS", "NODE_PATH", "CLAUDE_KIT_INDEXER"];
/// Commands after which a relative path means another file.
const MOVERS: &[&str] = &["cd", "popd", "pushd", "set-location"];
/// Endings of the files a run's own output goes to.
const LOG_ENDINGS: &[&str] = &[".err", ".log", ".out", ".txt"];

const SCRIPT_ENDINGS: &[&str] = &[".bat", ".cjs", ".cmd", ".js", ".mjs", ".pl", ".ps1", ".py", ".rb", ".sh", ".ts"];

/// Where the line runs, for the paths it names.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub dir: &'a str,
    pub kit_root: &'a str,
    /// The user's home folder, "" when not known.
    pub home: &'a str,
}

/// The kind of `command`, and the first word that made it so.
pub fn kind_of(command: &str, powershell: bool, place: Place) -> (Kind, String) {
    let mut top = (Kind::Reader, String::new());
    let mut parts = segments(command, powershell);
    // PowerShell assigns with spaces and in more ways than are read here: no variable of its lines is.
    let values = if powershell { Variables::default() } else { assigned(&parts) };
    let setting: Vec<usize> = (0..parts.len()).filter(|&at| sets_a_variable(&parts[at], powershell)).collect();
    let env_or_assignment = powershell && (command.to_lowercase().contains("$env:") || (command.contains('$') && command.contains('=')));
    let moves = parts.iter().any(|segment| lead_of(&segment.words).is_some_and(|(lead, _)| MOVERS.contains(&lead.as_str())));
    let loads = LOADING_VARIABLES.iter().any(|name| command.contains(name));
    for (at, segment) in parts.iter_mut().enumerate() {
        if let Some(script) = node_script(&segment.words) {
            // Only a script's path is read through a variable: a command word or a flag stays as written.
            let value = values.expanded(&segment.words[script], at).filter(|path| !path.starts_with('-'));
            let own = value.as_ref().map(|_| at - 1);
            if let Some(path) = value {
                segment.words[script] = path;
            }
            let alone = !env_or_assignment && setting.iter().all(|&other| Some(other) == own);
            match known_path(&segment.words[script], if alone { place.home } else { "" }, moves) {
                Some(path) if !loads => segment.words[script] = path,
                _ => segment.words[script].push(COMPUTED),
            }
        }
        let (kind, lead) = segment_kind(segment, powershell, place);
        if kind > top.0 {
            top = (kind, lead);
        }
    }
    top
}

/// Where the script stands among the words of a `node` command.
fn node_script(words: &[String]) -> Option<usize> {
    let (lead, args) = lead_of(words)?;
    let at = args.iter().position(|arg| !arg.starts_with('-'))?;
    (lead == "node").then_some(words.len() - args.len() + at)
}

pub(crate) fn segment_kind(segment: &Segment,powershell: bool, place: Place) -> (Kind, String) {
    let written = segment.targets.iter().map(|target| target_kind(target)).max().unwrap_or(Kind::Reader);
    let Some((lead, args)) = lead_of(&segment.words) else { return (written, ">".to_string()) };
    let first_arg = segment.words.len() - args.len();
    let expands = lead == "node" && segment.globbed.iter().any(|&at| at >= first_arg);
    let run = if expands { Kind::Unlisted } else { word_kind(&lead, args, powershell, place) };
    if written > run { (written, format!("{lead} >")) } else { (run, lead) }
}

/// The command word without its folder and ending, past assignments and wrappers, and what follows it.
pub(crate) fn lead_of(words: &[String]) -> Option<(String, &[String])> {
    let mut wrapped = false;
    for (at, word) in words.iter().enumerate() {
        let assigns = word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        let of_wrapper = wrapped && (word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit()));
        if assigns || of_wrapper {
            continue;
        }
        let name = word.rsplit(['/', '\\']).next().unwrap_or(word).to_lowercase();
        let name = [".exe", ".cmd", ".bat"].iter().find_map(|ending| name.strip_suffix(ending)).unwrap_or(&name).to_string();
        if WRAPPERS.contains(&name.as_str()) {
            wrapped = true;
            continue;
        }
        // A program the project built. A script there was written, not built, and can do anything.
        let script = SCRIPT_ENDINGS.iter().any(|ending| word.to_lowercase().ends_with(ending));
        let built = !script && word.replace('\\', "/").split('/').any(|part| matches!(part, "target" | "build"));
        return Some((if built { "make".to_string() } else { name }, &words[at + 1..]));
    }
    None
}

pub(crate) fn target_kind(target: &str) -> Kind {
    let target = target.to_lowercase();
    if target.starts_with('&') || matches!(target.as_str(), "/dev/null" | "$null" | "nul" | "/dev/stderr" | "/dev/stdout") {
        Kind::Reader
    } else if LOG_ENDINGS.iter().any(|ending| target.ends_with(ending)) && !target.contains(".ai") {
        Kind::Builder
    } else {
        Kind::Unlisted
    }
}

fn word_kind(lead: &str, args: &[String], powershell: bool, place: Place) -> Kind {
    let has = |wanted: &[&str]| args.iter().any(|arg| wanted.contains(&arg.as_str()));
    match lead {
        "git" => git_kind(args),
        "cargo" => match args.iter().find(|arg| !arg.starts_with(['-', '+'])) {
            Some(sub) if CARGO_REWRITERS.contains(&sub.as_str()) || has(&["--fix"]) => Kind::Rewriter,
            _ => Kind::Builder,
        },
        "sed" | "perl" => {
            let in_place = |arg: &String| arg.starts_with("--in-place") || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('i'));
            if args.iter().any(in_place) || lead == "perl" { Kind::Unlisted } else { Kind::Reader }
        }
        "find" => if has(FIND_ACTIONS) { Kind::Unlisted } else { Kind::Reader },
        "tee" => args.iter().filter(|arg| !arg.starts_with('-')).map(|arg| target_kind(arg)).max().unwrap_or(Kind::Reader),
        "curl" | "wget" => if lead == "wget" || has(&["-o", "-O", "--output"]) { Kind::Unlisted } else { Kind::Reader },
        "node" => node_kind(args, place),
        "python" | "python3" | "py" => match args.first().map(String::as_str) {
            Some("--version" | "-V") => Kind::Reader,
            Some("-m") if args.get(1).is_some_and(|module| matches!(module.as_str(), "pytest" | "pip" | "mypy" | "venv" | "http.server")) => Kind::Builder,
            _ => Kind::Unlisted,
        },
        // A script handed on, to a shell or to a detached run, is not read.
        "builds" => if runs_a_script(args) { Kind::Unlisted } else { Kind::Builder },
        _ if READERS.contains(&lead) || READER_PREFIXES.iter().any(|prefix| lead.starts_with(prefix)) => Kind::Reader,
        _ if BUILDERS.contains(&lead) => Kind::Builder,
        _ if REWRITERS.contains(&lead) => Kind::Rewriter,
        // Reading a variable or a value, as `$x` or `$x.Count` alone on a PowerShell line does.
        _ if powershell && lead.starts_with('$') && args.is_empty() => Kind::Reader,
        _ if !place.kit_root.is_empty() && Path::new(place.kit_root).join("bin").join(lead).is_file() => kit_kind(lead),
        _ => Kind::Unlisted,
    }
}

fn runs_a_script(args: &[String]) -> bool {
    args.iter().any(|arg| arg.starts_with("--run"))
}

/// A command of the line can set a variable.
fn sets_a_variable(segment: &Segment, powershell: bool) -> bool {
    let setter = lead_of(&segment.words).is_some_and(|(lead, args)| {
        SETTERS.contains(&lead.as_str())
            || (powershell && PWSH_SETTERS.contains(&lead.as_str()))
            || (lead == "printf" && args.iter().any(|arg| arg.starts_with("-v")))
    });
    setter || segment.words.iter().any(|word| assigns(word))
}

/// A path with forward slashes, the MSYS form `/c/…` as `c:/…`.
fn native(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut parts = path.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(""), Some(drive), Some(rest)) if cfg!(windows) && drive.len() == 1 => format!("{drive}:/{rest}"),
        _ => path,
    }
}

/// A script's path with `~`, `$HOME` and `$USERPROFILE` put in as `home`. None when the file it names is not known:
/// no `home` to put in, another variable, or a relative path on a line that changes folder (`moves`).
fn known_path(path: &str, home: &str, moves: bool) -> Option<String> {
    let path = path.replace('\\', "/");
    let below = FOLDERS.iter().find_map(|folder| path.strip_prefix(folder)).or_else(|| path.strip_prefix("~/"));
    let whole = match below {
        Some(rest) if !home.is_empty() => format!("{}/{rest}", home.trim_end_matches(['/', '\\'])),
        Some(_) => return None,
        None => path.clone(),
    };
    let whole = native(&whole);
    let anchored = whole.starts_with('/') || whole.as_bytes().get(1) == Some(&b':');
    (!whole.contains(['$', '~', COMPUTED, LITERAL]) && (anchored || !moves)).then_some(whole)
}

/// The listed script of the kit at `path`, lying in the kit's own folder or a published runtime under `home`.
fn kit_script<'a>(path: &str, place: Place<'a>) -> Option<&'static str> {
    let folder = |dir: &str| jspath::slashed(&native(dir)).trim_end_matches('/').to_lowercase();
    let below = |root: &str| (!root.is_empty()).then(|| path.strip_prefix(&format!("{}/", folder(root)))).flatten();
    let runtime = (!place.home.is_empty())
        .then(|| path.strip_prefix(&format!("{}/.claude/claude-kit-runtime/", folder(place.home))))
        .flatten()
        .and_then(|rest| rest.split_once('/').map(|(_, rest)| rest));
    let inside = below(place.kit_root).or(runtime)?;
    TRUSTED_SCRIPTS.iter().find(|script| **script == inside).copied()
}

/// `X=`, `X+=`, `X[0]=`, `${X:=}`, or the bare `=` of a spaced assignment.
fn assigns(word: &str) -> bool {
    let rest = word.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let named = rest.len() < word.len() && (rest.starts_with('=') || rest.starts_with("+=") || (rest.starts_with('[') && rest.contains('=')));
    named || word.starts_with('=') || (word.contains("${") && word.contains('='))
}

fn git_kind(args: &[String]) -> Kind {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if GIT_VALUE_FLAGS.contains(&arg.as_str()) {
            rest.next();
        } else if !arg.starts_with('-') {
            return match arg.as_str() {
                sub if GIT_READERS.contains(&sub) => Kind::Reader,
                sub if GIT_BUILDERS.contains(&sub) => Kind::Builder,
                sub if GIT_PATCHERS.contains(&sub) => Kind::Unlisted,
                _ => Kind::Rewriter,
            };
        }
    }
    Kind::Reader
}

fn kit_kind(name: &str) -> Kind {
    if KIT_REWRITERS.contains(&name) { Kind::Rewriter } else { Kind::Builder }
}

/// A test run by node's own `--test`, or a listed script of the kit; any other call is unlisted.
fn node_kind(args: &[String], place: Place) -> Kind {
    let at = args.iter().position(|arg| !arg.starts_with('-'));
    let (options, rest) = args.split_at(at.unwrap_or(args.len()));
    let worked_out = |arg: &String| arg.contains(['$', COMPUTED, LITERAL]);
    if rest.iter().any(worked_out) || options.iter().any(|arg| !NODE_OPTIONS.contains(&arg.as_str())) {
        return Kind::Unlisted;
    }
    if options.iter().any(|arg| arg == "--test") {
        return Kind::Builder;
    }
    let Some(script) = rest.first() else {
        return if options.iter().any(|arg| arg == "--version" || arg == "-v") { Kind::Builder } else { Kind::Unlisted };
    };
    let path = jspath::slashed(&jspath::resolve(Style::native(), place.dir, &[script])).to_lowercase();
    match kit_script(&path, place) {
        Some(found) if !(found.ends_with("build-status.mjs") && runs_a_script(rest)) => Kind::Builder,
        _ => Kind::Unlisted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIT: &str = if cfg!(windows) { "D:/kit" } else { "/kit" };
    const HOME_DIR: &str = if cfg!(windows) { "C:\\Users\\U s" } else { "/c/Users/U s" };
    const PLACE: Place = Place { dir: KIT, kit_root: KIT, home: HOME_DIR };

    fn kind(command: &str) -> Kind {
        kind_of(command, false, PLACE).0
    }

    /// Only the listed scripts of the kit, under its real folders, with words the shell takes as written.
    #[test]
    fn a_node_call_is_trusted_only_for_a_listed_kit_script() {
        const T: &str = "\"$HOME/.claude/claude-kit-runtime/current/scripts/t.mjs\"";
        for command in [
            format!("node {T} notes KIT-T1 'a {{b}} *c'"),
            "node ~/.claude/claude-kit-runtime/fe6073dc/scripts/cap.mjs bug x".to_string(),
            "node \"${USERPROFILE}/.claude/claude-kit-runtime/current/scripts/q.mjs\" code x".to_string(),
            "node /kit/scripts/gate-strictness.mjs report".replace("/kit", KIT),
            "node --no-warnings scripts/broker/build-status.mjs --result run-1".to_string(),
            "node --test scripts/a.test.mjs".to_string(),
            "node --version".to_string(),
        ] {
            assert_eq!(kind(&command), Kind::Builder, "{command}");
        }
        for command in [
            // Not on the list: these run what the caller hands them.
            "node scripts/run-child.mjs x".to_string(),
            "node scripts/broker/build-run.mjs x".to_string(),
            "node scripts/broker/detached-run.mjs x".to_string(),
            "node scripts/broker/wait.mjs j-1".to_string(),
            "node scripts/broker/build-status.mjs --run x".to_string(),
            "node hooks/x.test.mjs".to_string(),
            "node scripts/x.test.mjs".to_string(),
            "node scripts/land-patch.mjs".to_string(),
            // Not the kit's folders.
            "node /tmp/claude-kit-runtime/x/scripts/t.mjs".to_string(),
            "node /tmp/scripts/t.mjs".to_string(),
            "node ~other/.claude/claude-kit-runtime/current/scripts/t.mjs".to_string(),
            "cd /tmp && node scripts/t.mjs".to_string(),
            // A word the shell or node works out.
            format!("node {T} notes \"$X\""),
            format!("node {T} notes '$X'"),
            format!("node {T} notes $(cat f)"),
            format!("node {T} notes {{a,b}}"),
            format!("node {T} notes *.md"),
            "node scripts/t.mj?".to_string(),
            "node --test scripts/*.test.mjs".to_string(),
            // Options and variables that load other code.
            "node -r ./x.js scripts/t.mjs".to_string(),
            "node --import=./x.mjs scripts/t.mjs".to_string(),
            "node scratch.js --test".to_string(),
            "NODE_OPTIONS=--require=./x.js node scripts/t.mjs".to_string(),
            "CLAUDE_KIT_INDEXER=x.js node scripts/t.mjs".to_string(),
        ] {
            assert_eq!(kind(&command), Kind::Unlisted, "{command}");
        }
        let no_home = Place { home: "", ..PLACE };
        assert_eq!(kind_of(&format!("node {T}"), false, no_home).0, Kind::Unlisted);
    }

    #[track_caller]
    fn all(kind_wanted: Kind, commands: &[&str]) {
        for command in commands {
            assert_eq!(kind(command), kind_wanted, "{command}");
        }
    }

    /// A script handed to a shell is read as that shell gets it.
    #[test]
    fn a_line_read_again_hides_no_command() {
        all(Kind::Unlisted, &[
            "bash -c 'echo \"$(python fix.py)\"'",
            "bash -c \"echo \\\"\\$(python fix.py)\\\"\"",
            "builds --run 'echo \"$(python fix.py)\"'",
            "bash -c 'bash -c \"echo \\$(python fix.py)\"'",
            // The outer shell puts text into the script before the inner one reads it.
            "bash -c \"echo $(cat payload)\"",
            "bash -c \"echo $PAYLOAD\"",
            "builds --run \"echo ${PAYLOAD}\"",
            // A backslash double quotes keep.
            "bash -c \"echo \\'; python fix.py\"",
            // ANSI-C quoting.
            "echo $'a\\'b' ; python fix.py",
            "bash -c $'echo a\\npython fix.py'",
            "bash -c $'echo \\x3b python fix.py'",
            // PowerShell runs every word after -Command.
            "pwsh -Command echo ';' python fix.py",
            // The script runs, not the text after it.
            "bash fix.sh -c 'echo'",
            // An unquoted heredoc runs its substitutions.
            "cat <<EOF\n$(python fix.py)\nEOF",
            "cat <<EOF\n`python fix.py`\nEOF",
        ]);
        all(Kind::Reader, &["cat <<'EOF'\n$(python fix.py)\nEOF", "cat <<EOF\n$HOME\nEOF"]);
    }

    /// Text inside a shell's `-c` or a detached run's `--run` is not read.
    #[test]
    fn a_script_handed_on_is_compared() {
        all(Kind::Unlisted, &[
            "bash -c 'ls'",
            "bash -e -x -c 'ls -l'",
            "cd x && find . -name a; bash -c 'ls'",
            "builds --run \"cargo test -p x\"",
            "builds --run 'ls'",
            "builds --run=ls",
            "node /kit/scripts/broker/build-status.mjs --run 'ls'",
            "D:/kit/bin/builds --run ls",
            "bash -ex fix.sh -c 'echo'",
            "bash -ep x -c 'echo'",
            "bash -o pipefail -c 'ls'",
            "bash -c 'ls' more",
            "bash -c 'echo $x'",
            "HOME=/tmp/p; bash -c \"ls $HOME/a\"",
            "HOME=/tmp/p bash -c 'ls $HOME'",
            "export USERPROFILE=/p && bash -c 'ls $USERPROFILE'",
            "read -r HOME < f; bash -c 'ls $HOME'",
            "eval \"$x\"; bash -c 'ls $HOME'",
            "source env.sh; builds --run 'ls ${HOME}/a'",
            ". ./env.sh && bash -c 'ls $USERPROFILE'",
            "bash -c 'HOME=/p; ls $HOME'",
            "bash -c \"echo \\$HOME\"",
            "bash -c \"grep x $HOME/a\"",
            "bash -c 'ls $HOME'",
            "bash -c 'ls ~/a'",
            "bash -c 'echo `date`'",
            "builds --run 'ls $Home'",
            "export $(cat f); bash -c 'echo a'",
            "read ${N}ME; bash -c 'echo a'",
            "printf -v \"$n\" x; bash -c 'echo a'",
            "BASH_ENV=x bash -c 'echo a'",
            "env ZDOTDIR=/p zsh -c 'echo a'",
            "ENV+=x; sh -c 'echo a'",
            "declare X; bash -c 'echo a'",
            "unset X; builds --run 'ls'",
            "for f in a; do bash -c 'echo a'; done",
            "bash -lc 'echo a'",
            "bash -l -c 'echo a'",
            "bash --login -c 'echo a'",
        ]);
        all(Kind::Builder, &["builds --result run-1", "builds --wait a.rs"]);
        let powershell = |command: &str| kind_of(command, true, PLACE).0;
        assert_eq!(powershell("$env:BASH_ENV = 'x'; bash -c 'echo a'"), Kind::Unlisted);
        assert_eq!(powershell("Set-Item env:BASH_ENV x; bash -c 'echo a'"), Kind::Unlisted);
        assert_eq!(powershell("pwsh -NoProfile -NonInteractive -Command 'Get-Content a'"), Kind::Unlisted);
        assert_eq!(powershell("pwsh -File x.ps1 -Command 'Get-Content a'"), Kind::Unlisted);
    }

    /// A folder variable in a script's path is the folder only on a line that sets nothing else.
    #[test]
    fn a_script_path_is_literal_or_the_one_variable_just_before_it() {
        const T: &str = "\"$HOME/.claude/claude-kit-runtime/current/scripts/t.mjs\"";
        for command in [format!("node {T} notes"), format!("cd /d && node {T}"), format!("T={T}; node \"$T\""), format!("T={T}\nnode \"$T\"")] {
            assert_eq!(kind(&command), Kind::Builder, "{command}");
        }
        for command in [
            format!("HOME=/tmp/p; node {T}"),
            format!("HOME=/tmp/p; T={T}; node \"$T\""),
            format!("export A=1; node {T}"),
            format!("HOME=/tmp/p; node ~/.claude/claude-kit-runtime/current/scripts/t.mjs"),
            format!("T={T}; cd /d && node \"$T\""),
            format!("false && T={T}; node \"$T\""),
            format!("T={T} | node \"$T\""),
            format!("(T={T}); node \"$T\""),
            format!("T={T} A=1; node \"$T\""),
            "node D:/kit/scripts/$name.mjs".to_string(),
        ] {
            assert_eq!(kind(&command), Kind::Unlisted, "{command}");
        }
        let powershell = |command: &str| kind_of(command, true, PLACE).0;
        assert_eq!(powershell(&format!("node {T}")), Kind::Builder);
        assert_eq!(powershell(&format!("$env:HOME='x'; node {T}")), Kind::Unlisted);
        assert_eq!(powershell(&format!("$a = 1; node {T}")), Kind::Unlisted);
        assert_eq!(powershell(&format!("Get-Item $env:TEMP; node {T}")), Kind::Unlisted);
    }

    #[test]
    fn lines_that_only_read_cost_nothing() {
        all(Kind::Reader, &[
            "git status --short | head -5",
            "cat src/b.mjs | grep export 2>/dev/null",
            "git -C /x -c a=b log -1 --format=\"a <b@c.d>\" | head -1",
            "for f in a b; do sed -n 1,5p $f; done",
            "cd /x && find . -name '*.rs' | grep -n foo",
            "echo \"$(git rev-parse HEAD)\"",
            "FOO=1 ls",
        ]);
        assert_eq!(kind_of("Get-Content a.rs | Select-Object -First 3", true, PLACE).0, Kind::Reader);
    }

    #[test]
    fn builds_tests_and_kit_scripts_write_their_own_output() {
        all(Kind::Builder, &[
            "cd src && mkdir -p ../target/logs && timeout 165 cargo test -p x -- --nocapture > ../target/logs/t.log 2>&1; echo exit=$?",
            "cd src && time (timeout 168 cargo +nightly test -p x > ../target/t.txt 2>&1; echo exit=$?)",
            "node scripts/t.mjs status KIT-T1 done",
            "node --no-warnings \"/c/Users/U s/.claude/claude-kit-runtime/current/scripts/t.mjs\" open | tail -3",
            "git add a && git commit -F /tmp/m.txt",
            "./target/debug/game.exe --probe | tee /tmp/x.log",
            "./build/tests/unit-1.2 && ../target/release/tool",
        ]);
    }

    #[test]
    fn a_kit_script_named_through_a_variable_is_that_script() {
        all(Kind::Builder, &[
            "cd /d; T=\"$HOME/.claude/claude-kit-runtime/current/scripts/t.mjs\"; node \"$T\" notes KIT-T1 \"x\" | tail -1; cd .ai/tickets && git add a.md && git commit -q -m x",
            "C=\"$HOME/.claude/claude-kit-runtime/current/scripts/cap.mjs\"; node \"${C}\" bug \"x\"",
        ]);
        all(Kind::Unlisted, &[
            "node \"$T\" notes KIT-T1 x",
            "xargs grep -n foo",
            "find . | xargs cat",
            "cd /x && find . -name '*.rs' | xargs grep -n foo",
            // The assignment is not the whole command just before the script, or may not have run.
            "cd /d && T=\"$HOME/x/claude-kit-runtime/current/scripts/t.mjs\"; node \"$T\"",
            "T=\"$HOME/x/claude-kit-runtime/current/scripts/t.mjs\"; cd /d && node \"$T\"",
            "T=scratch.js; node \"$T\"",
            "T=scripts/t.mjs; T=scratch.js; node $T",
            "T=scripts/t.mjs; read T; node $T",
            "T=$(cat name); node \"$T\"",
        ]);
    }

    #[test]
    fn a_variable_the_line_does_not_surely_hold_is_compared() {
        for command in [
            "C=\"rm src/cat\"; $C",
            "C=\"cp a b/build/x\"; $C",
            "C=cat; $C",
            "T=scripts/t.mjs; T+=x; node \"$T\"",
            "T=scripts/t.mjs; T[0]=x; node \"$T\"",
            "T=scripts/t.mjs; read T<<<scratch.js; node \"$T\"",
            "T=scripts/t.mjs; : ${T:=x}; node \"$T\"",
            "T=scripts/$(cat name); node \"$T\"",
            "T=scripts/`cat name`; node \"$T\"",
            "node scripts/$(cat name)",
            "node \"$T\"; T=scripts/t.mjs",
            "T=scripts/t.mjs; source env.sh; node \"$T\"",
            "IFS=.; T=scripts/t.mjs; node $T",
            "T=\"scripts/t.mjs x\"; node $T",
            "T=scripts/*.mjs; node $T",
            "T=\"scripts/$name\"; node $T",
            "T=scripts/t.mjs; node '$T'",
            "T=scripts/t.mjs; node \\$T",
            "T=scripts/t.mjs; node \"\\$T\"",
        ] {
            assert_eq!(kind(command), Kind::Unlisted, "{command}");
        }
        let powershell = kind_of("T=scripts/t.mjs; $T = 'scratch.js'; node $T", true, PLACE).0;
        assert_eq!(powershell, Kind::Unlisted);
    }

    #[test]
    fn formatters_and_git_may_rewrite_source() {
        all(Kind::Rewriter, &["cargo fmt", "git checkout -- src/a.mjs", "git mv a b && sed -n 1p b", "npm run build", "cargo clippy --fix", "git stash pop", "npx prettier -w ."]);
    }

    #[test]
    fn anything_else_is_compared() {
        all(Kind::Unlisted, &[
            "sed -i s/a/b/ src/a.mjs",
            "./build/gen.sh",
            "target\\tools\\gen.PY --all",
            "sed -ni 1p src/a.mjs",
            "(sed --in-place s/a/b/ src/a.mjs)",
            "cat src/b.mjs 2>/dev/null | head -1 > src/a.mjs",
            "{ echo x > src/a.mjs; }",
            "node scratch.js",
            "node -e \"require('fs').writeFileSync('scripts/t.mjs','x')\"",
            "python - <<'EOF'\nopen('a.rs','w')\nEOF",
            "builds --run \"sed -i s/a/b/ src/a.mjs\"",
            "git apply x.patch",
            "echo x >> .ai/SESSION.txt",
            "cargo test && echo \"$(python fix.py)\"",
            "cp a.rs b.rs",
            "bash -c 'mv a.rs b.rs'",
            "xargs -n 1 rm",
            "find . -name '*.rs' -exec sed -i s/a/b/ {} +",
        ]);
    }
}
