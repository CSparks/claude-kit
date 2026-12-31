//! What a shell command says about `claims --release` (hooks/lib/claims-release-match.mjs, KIT-T1288, KIT-T1537). A
//! command invokes claims when a segment's command word names it, when the script argument of a runtime does, when a
//! quoted body of a shell launcher or a substitution invokes it, or when a code string or a pipe into a shell holds it.

use std::sync::LazyLock;

use kit_shell::shell_segments::{blind_segments, is_wholly_quoted, segments, shell_of_tool, shell_tokens, unquote_spans, Segment};
use regex::Regex;

const STAMP_WORDS: [&str; 8] =
    ["releaseDead", "releaseAgent", "releaseClaims", "releaseOwn", "recordDoneCall", "takeDoneCall", "CLAUDE_KIT_CLAIMS_STAMP", "claims-stamps"];
const INERT_COMMANDS: [&str; 6] = ["echo", "printf", "q", "t", "cap", "rem"];
const READING_COMMANDS: [&str; 7] = ["cd", "cut", "grep", "head", "tail", "tr", "wc"];
const WRAPPERS: [&str; 8] = ["env", "sudo", "time", "nohup", "exec", "command", "call", "start"];
const MORE_WRAPPERS: [&str; 2] = ["xargs", "timeout"];
const INTERPRETERS: [&str; 11] =
    ["bash", "sh", "zsh", "dash", "ksh", "powershell", "pwsh", "cmd", "eval", "builds", "iex"];
const MORE_INTERPRETERS: [&str; 1] = ["invoke-expression"];
const RUNTIMES: [&str; 8] = ["node", "nodejs", "bun", "deno", "python", "python3", "py", "perl"];
const MORE_RUNTIMES: [&str; 1] = ["ruby"];
const MAX_DEPTH: usize = 3;
const QUOTE_MARKS: [char; 4] = ['"', '\'', '`', '^'];

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\s/.=:,;(){}$<>|&@!*?\[\]]+"));
static SUBSTITUTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`|[<>]\("));
static COMMAND_EXTENSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\.(?:exe|cmd)$"));
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_]\w*(?:\[[^\]]*\])?\+?="));
static OPENER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:\$\(|[(`{]|[<>]\()+"));
static SUBSTITUTION_BODY: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(([^)]*)\)|`([^`]*)`"));
static SINGLE_QUOTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"'[^']*'"));
static QUOTED_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|'[^']*'"#));
static NO_FILE_REDIRECT: LazyLock<Regex> = LazyLock::new(|| pattern(r"[0-9]?>&[0-9]|[0-9&]?>\s*/dev/null"));
static CMD_SWITCH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^/[a-z]$"));
static CODE_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:-e|--eval|-p|--print|-c)$"));

fn pieces(token: &str) -> Vec<String> {
    let word = unquote_spans(token).replace(QUOTE_MARKS, "");
    [word.replace('\\', "/"), word.replace('\\', "")]
        .iter()
        .flat_map(|v| SEPARATORS.split(v).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>())
        .collect()
}

const POWERSHELL: &str = "powershell";
/// What PowerShell runs a command in, wherever it stands in the words of another.
const GROUPS: [char; 4] = ['(', ')', '{', '}'];

fn is_assignment(token: &str) -> bool {
    ASSIGNMENT.is_match(&unquote_spans(token))
}

/// The tokens of a segment; in PowerShell each unquoted group mark is one of its own, so the command in a group leads.
pub fn tokens_of(text: &str, shell: &str) -> Vec<String> {
    if shell != POWERSHELL {
        return shell_tokens(text);
    }
    let mut apart = String::with_capacity(text.len());
    let mut from = 0;
    let mut add = |plain: &str, quoted: &str| {
        for c in plain.chars() {
            if GROUPS.contains(&c) {
                apart.extend([' ', c, ' ']);
            } else {
                apart.push(c);
            }
        }
        apart.push_str(quoted);
    };
    for span in QUOTED_SPAN.find_iter(text) {
        add(&text[from..span.start()], span.as_str());
        from = span.end();
    }
    add(&text[from..], "");
    shell_tokens(&apart)
}

/// Whether the words of a segment run a command of their own.
fn runs_within(text: &str, shell: &str) -> bool {
    SUBSTITUTION.is_match(text) || (shell == POWERSHELL && QUOTED_SPAN.replace_all(text, "").contains(GROUPS))
}

/// The parsed command is one echo/printf/q/t/cap/rem segment that runs no command within: it only prints.
pub fn only_prints(parts: &[Segment], shell: &str) -> bool {
    let [only] = parts else { return false };
    INERT_COMMANDS.contains(&command_word(&shell_tokens(&only.text)).as_str()) && !runs_within(&only.text, shell)
}

/// The command word of a segment's tokens: its base name, lower case; "" for an assignment, which is no command.
pub fn command_word(tokens: &[String]) -> String {
    let first = tokens.first().map_or("", String::as_str);
    if is_assignment(first) {
        return String::new();
    }
    let word = unquote_spans(first).replace('\\', "/");
    let base = word.rsplit('/').next().unwrap_or("");
    COMMAND_EXTENSION.replace(base, "").to_lowercase()
}

fn names_claims(token: &str) -> bool {
    pieces(token).iter().any(|w| w.eq_ignore_ascii_case("claims"))
}

fn is_release_flag(word: &str) -> bool {
    word.eq_ignore_ascii_case("--release")
}

fn quoted_body(token: &str) -> Option<&str> {
    (token.len() >= 2 && is_wholly_quoted(token) && token.contains(char::is_whitespace)).then(|| &token[1..token.len() - 1])
}

/// Every command of the line prints, searches, moves to a folder or filters such output, with no command substitution and
/// no redirect to a file: whatever its words name, nothing runs them.
fn only_reads(parts: &[Segment], shell: &str) -> bool {
    !parts.is_empty()
        && parts.iter().all(|segment| {
            let word = command_word(&shell_tokens(&segment.text));
            let bare = QUOTED_SPAN.replace_all(&segment.text, "");
            among(&word, [&INERT_COMMANDS, &READING_COMMANDS])
                && !runs_within(&segment.text, shell)
                && !NO_FILE_REDIRECT.replace_all(&bare, "").contains(['<', '>'])
        })
}

fn among(word: &str, lists: [&[&str]; 2]) -> bool {
    lists.iter().any(|list| list.contains(&word))
}

struct Invocation {
    tokens: Vec<String>,
    /// The token that names claims; `None` for a code string or a pipe.
    at: Option<usize>,
}

struct Scan<'a> {
    shell: &'a str,
    found: Vec<Invocation>,
}

impl Scan<'_> {
    fn invocations_at(&mut self, tokens: &[String], start: usize, depth: usize) {
        // A loop over wrapper words: a line of thousands of them must not grow the stack.
        let mut start = Some(start);
        while let Some(at) = start {
            start = self.invocation_from(tokens, at, depth);
        }
    }

    /// The invocation the command word at `start` makes; where that word only wraps another, the index of the other.
    fn invocation_from(&mut self, tokens: &[String], start: usize, depth: usize) -> Option<usize> {
        let word = |k: usize| -> String {
            if k == start { OPENER.replace(&tokens[k], "").into_owned() } else { tokens[k].clone() }
        };
        let skipped = |token: &str| matches!(token, "" | "&") || ASSIGNMENT.is_match(token);
        let mut i = start;
        while i < tokens.len() && skipped(&unquote_spans(&word(i))) {
            i += 1;
        }
        if i >= tokens.len() {
            return None;
        }
        let lead = word(i);
        if names_claims(&lead) {
            let tokens = (0..tokens.len()).map(word).collect();
            self.found.push(Invocation { tokens, at: Some(i) });
            return None;
        }
        let base = command_word(std::slice::from_ref(&lead));
        let rest = &tokens[i + 1..];
        // `cmd /c`, `timeout 5`: the switch and the number are the wrapper's own.
        let own = |t: &str| t.starts_with('-') || CMD_SWITCH.is_match(t) || t.bytes().all(|b| b.is_ascii_digit());
        let operand = || rest.iter().position(|t| !own(t) && !ASSIGNMENT.is_match(&unquote_spans(t)));
        if among(&base, [&INTERPRETERS, &MORE_INTERPRETERS]) {
            let bodies: Vec<&str> = rest.iter().filter_map(|t| quoted_body(t)).collect();
            if !bodies.is_empty() {
                for body in bodies {
                    self.scan(body, depth);
                }
            } else {
                return operand().map(|next| i + 1 + next);
            }
        } else if among(&base, [&WRAPPERS, &MORE_WRAPPERS]) {
            return operand().map(|next| i + 1 + next);
        } else if among(&base, [&RUNTIMES, &MORE_RUNTIMES]) {
            if let Some(code) = rest.iter().position(|t| CODE_FLAG.is_match(t)) {
                if rest[code + 1..].iter().any(|t| names_claims(t)) {
                    self.found.push(Invocation { tokens: tokens.to_vec(), at: None });
                }
                return None;
            }
            if let Some(script) = rest.iter().position(|t| !t.starts_with('-')) {
                if names_claims(&rest[script]) {
                    self.found.push(Invocation { tokens: tokens.to_vec(), at: Some(i + 1 + script) });
                }
            }
        }
        None
    }

    fn scan(&mut self, text: &str, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        let depth = depth + 1;
        let parsed = segments(text, self.shell);
        let ambiguous = parsed.ambiguous();
        let parts = if ambiguous { blind_segments(text) } else { parsed.parts };
        for segment in &parts {
            let tokens: Vec<String> = if ambiguous {
                segment.text.split_whitespace().map(str::to_string).collect()
            } else {
                tokens_of(&segment.text, self.shell)
            };
            let openers = tokens.iter().enumerate().skip(1).filter(|(_, t)| OPENER.is_match(t)).map(|(k, _)| k);
            for start in std::iter::once(0).chain(openers) {
                self.invocations_at(&tokens, start, depth);
            }
            let unquoted = SINGLE_QUOTED.replace_all(&segment.text, "");
            for body in SUBSTITUTION_BODY.captures_iter(&unquoted) {
                self.scan(body.get(1).or_else(|| body.get(2)).map_or("", |m| m.as_str()), depth);
            }
            let lead = tokens.iter().position(|token| !is_assignment(token)).unwrap_or(tokens.len());
            let fed = command_word(&tokens[lead..]);
            if segment.after == "|"
                && among(&fed, [&INTERPRETERS, &MORE_INTERPRETERS]) | among(&fed, [&RUNTIMES, &MORE_RUNTIMES])
                && text.split_whitespace().any(names_claims)
            {
                self.found.push(Invocation { tokens, at: None });
            }
        }
    }
}

fn invocations(command: &str, shell: &str) -> Vec<Invocation> {
    let mut scan = Scan { shell, found: Vec::new() };
    scan.scan(command, 0);
    scan.found
}

/// A variable assigned a path that names claims: `S=scripts/claims.mjs; node "$S" --release`.
fn assigns_claims(tokens: &[String]) -> bool {
    tokens.iter().any(|t| {
        let plain = unquote_spans(t);
        ASSIGNMENT.is_match(&plain) && names_claims(&ASSIGNMENT.replace(&plain, ""))
    })
}

/// Whether the line runs claims with a `wanted` flag, or (`hard`) names one of the words no command of a subagent may.
fn names_flag(command: &str, tool: &str, wanted: fn(&str) -> bool, hard: &[&str]) -> bool {
    let shell = shell_of_tool(tool);
    let parsed = segments(command, shell);
    let ambiguous = parsed.ambiguous();
    if !ambiguous && (only_prints(&parsed.parts, shell) || only_reads(&parsed.parts, shell)) {
        return false;
    }
    let tokens: Vec<String> = if ambiguous {
        command.split_whitespace().map(str::to_string).collect()
    } else {
        parsed.parts.iter().flat_map(|s| shell_tokens(&s.text)).collect()
    };
    let words: Vec<String> = tokens.iter().flat_map(|t| pieces(t)).collect();
    if words.iter().any(|w| hard.iter().any(|hard| w.eq_ignore_ascii_case(hard))) {
        return true;
    }
    if !words.iter().any(|w| wanted(w)) {
        return false;
    }
    let found = invocations(command, shell);
    // Blind segments split inside quotes, so an unpaired line needs the flag in the invocation's own segment.
    if ambiguous {
        return found.iter().any(|inv| inv.tokens.iter().flat_map(|t| pieces(t)).any(|w| wanted(&w)));
    }
    assigns_claims(&tokens) || !found.is_empty()
}

/// True when a subagent's command must be refused.
pub fn names_release(command: &str, tool: &str) -> bool {
    names_flag(command, tool, is_release_flag, &STAMP_WORDS)
}

/// The agent id the main thread's plain `claims --release <id>` names, or "".
pub fn release_target(command: &str, tool: &str) -> String {
    flag_argument(command, tool, is_release_flag)
}

/// Whether any command of the line runs claims with `--done`, however it is written.
pub fn names_done(command: &str, tool: &str) -> bool {
    names_flag(command, tool, |word| word.eq_ignore_ascii_case("--done"), &[])
}

/// The word that follows a flag `wanted` accepts in a plain claims invocation of the line, or "".
fn flag_argument(command: &str, tool: &str, wanted: fn(&str) -> bool) -> String {
    let shell = shell_of_tool(tool);
    if segments(command, shell).ambiguous() {
        return String::new();
    }
    for invocation in invocations(command, shell) {
        let Some(at) = invocation.at else { continue };
        let tokens: Vec<String> = invocation.tokens.iter().map(|t| unquote_spans(t)).collect();
        let Some(flag) = (at + 1..tokens.len()).find(|&i| wanted(&tokens[i])) else { continue };
        if let Some(id) = tokens.get(flag + 1).filter(|id| !id.is_empty() && !id.starts_with("--")) {
            return id.clone();
        }
    }
    String::new()
}
