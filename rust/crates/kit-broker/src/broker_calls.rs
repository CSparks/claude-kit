//! Which broker scripts and tools a shell command runs (hooks/lib/broker-calls.mjs, KIT-D115). A call is a segment's
//! command word; a mention inside another command's quoted argument is not one.

use std::sync::LazyLock;

use kit_shell::continued_lines::readings;
use kit_shell::deeper_commands::Deeper;
use kit_shell::js::SPACE_CLASS;
use kit_shell::shell_segments::segments;
use regex::Regex;

const WRAP_DEPTH: u32 = 4;
const SCRIPTS: [&str; 4] = ["submit", "wait", "watch", "broker"];
const SCRIPT_SUFFIX: &str = ".mjs";
const WRAPPERS: [&str; 9] = ["bash", "sh", "zsh", "dash", "cmd", "cmd.exe", "pwsh", "powershell", "powershell.exe"];
const EVAL: &str = "eval";
const LOOP_KEYWORDS: [&str; 8] = ["do", "then", "else", "elif", "while", "until", "if", "!"];
const BRACE: &str = "{";

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("fixed pattern")
}

static ENV_ASSIGN: LazyLock<Regex> = LazyLock::new(|| pattern("^[A-Za-z_][A-Za-z0-9_]*="));
/// One shell word: quoted and bare pieces with no space between them are one word, an unpaired quote a plain character.
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"(?:"[^"]*"|'[^']*'|[^{SPACE_CLASS}])+"#)));
static QUOTED_PIECE: LazyLock<Regex> = LazyLock::new(|| pattern(r#""([^"]*)"|'([^']*)'"#));
static DOUBLED_QUOTE_LITERAL: LazyLock<Regex> = LazyLock::new(|| pattern("^'(?:[^']|'')*''(?:[^']|'')*'$"));
static CARGO: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?i-u:cargo(?:\.exe)?)$"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokerCall {
    /// `submit`, `wait`, `watch` or `broker`.
    pub script: String,
    pub words: Vec<String>,
    /// The first positional word after the script, or empty.
    pub sub: String,
}

/// The last path component of a word, its quotes dropped.
fn base(word: &str) -> String {
    let word = word.replace(['"', '\''], "").replace('\\', "/");
    word.rsplit('/').next().unwrap_or("").to_string()
}

/// What a shell wrapper may be handed by one quoted word: its quoted pieces joined, and, for a single-quoted word with
/// doubled quotes, PowerShell's reading of it. Each with its continued lines joined.
fn wrapped_readings(word: &str) -> Vec<String> {
    let joined = QUOTED_PIECE.replace_all(word, "$1$2").into_owned();
    let doubled = DOUBLED_QUOTE_LITERAL.is_match(word).then(|| unquote(word).replace("''", "'"));
    std::iter::once(joined).chain(doubled).flat_map(|text| readings(&text, "bash")).collect()
}

/// The word without a matching pair of quotes around it.
pub(crate) fn unquote(word: &str) -> &str {
    ['"', '\''].iter().find_map(|&q| word.strip_prefix(q)?.strip_suffix(q)).unwrap_or(word)
}

fn words(text: &str) -> Vec<&str> {
    WORD.find_iter(text).map(|found| found.as_str()).collect()
}

/// A quoted word with something between its quotes.
fn is_wrapped_command(word: &str) -> bool {
    word.starts_with(['"', '\'']) && word.encode_utf16().count() > 2
}

fn is_wrapper(word: &str) -> bool {
    let name = base(word);
    WRAPPERS.iter().chain([&EVAL]).any(|w| w.eq_ignore_ascii_case(&name))
}

fn script_name(word: &str) -> Option<String> {
    let name = base(word).to_ascii_lowercase();
    let stem = name.strip_suffix(SCRIPT_SUFFIX)?;
    SCRIPTS.contains(&stem).then(|| stem.to_string())
}

fn call_of(words: &[&str]) -> Option<BrokerCall> {
    let at = words.iter().position(|w| !ENV_ASSIGN.is_match(w) && !LOOP_KEYWORDS.contains(w) && *w != BRACE)?;
    let head = base(words[at]).to_lowercase();
    let script_word = if head == "node" || head == "node.exe" {
        *words[at + 1..].iter().find(|w| !w.starts_with('-'))?
    } else {
        words[at]
    };
    let script = script_name(script_word)?;
    let from = words.iter().position(|w| *w == script_word)? + 1;
    let rest = &words[from..];
    let sub = rest.iter().find(|w| !w.starts_with('-')).copied().unwrap_or("");
    Some(BrokerCall { script, words: rest.iter().map(|w| w.to_string()).collect(), sub: sub.to_string() })
}

/// A line whose quoting cannot be paired is read word by word: each broker script word starts a call.
fn word_calls(command: &str) -> Vec<BrokerCall> {
    let words = words(command);
    (1..words.len()).filter(|&i| script_name(words[i]).is_some()).filter_map(|i| call_of(&words[i - 1..])).collect()
}

fn calls_at(command: &str, depth: u32) -> Vec<BrokerCall> {
    let parts = segments(command, "");
    let mut out = if parts.ambiguous() { word_calls(&parts.text) } else { Vec::new() };
    for segment in &parts.parts {
        let words = words(&segment.text);
        if let Some(call) = call_of(&words) {
            out.push(call);
            continue;
        }
        let lead = words.iter().find(|w| !ENV_ASSIGN.is_match(w));
        if lead.is_some_and(|lead| is_wrapper(lead)) {
            for word in words.iter().filter(|w| is_wrapped_command(w)) {
                if depth >= WRAP_DEPTH {
                    let calls = Deeper::from(*word).commands(&|name| script_name(name).is_some());
                    out.extend(calls.iter().filter_map(|call| call_of(&call.iter().map(String::as_str).collect::<Vec<_>>())));
                    continue;
                }
                let mut readings = wrapped_readings(word).into_iter().map(|inner| calls_at(&inner, depth + 1));
                out.extend(readings.find(|calls| !calls.is_empty()).unwrap_or_default());
            }
        }
    }
    out
}

pub fn broker_calls(command: &str) -> Vec<BrokerCall> {
    calls_at(command, 0)
}

fn tool_calls_at(command: &str, tool: &Regex, depth: u32, out: &mut Vec<Vec<String>>) {
    for segment in &segments(command, "").parts {
        let words = words(&segment.text);
        let Some(at) = words.iter().position(|w| !ENV_ASSIGN.is_match(w)) else { continue };
        if tool.is_match(&base(words[at])) {
            out.push(words[at + 1..].iter().map(|w| w.to_string()).collect());
        } else if is_wrapper(words[at]) {
            for word in words.iter().filter(|w| is_wrapped_command(w)) {
                if depth >= WRAP_DEPTH {
                    let calls = Deeper::from(*word).commands(&|name| tool.is_match(name));
                    out.extend(calls.into_iter().map(|call| call[1..].to_vec()));
                    continue;
                }
                let before = out.len();
                for inner in wrapped_readings(word) {
                    if out.len() == before {
                        tool_calls_at(&inner, tool, depth + 1, out);
                    }
                }
            }
        }
    }
}

/// The argument words of every segment whose command word matches `tool`, a shell wrapper's quoted argument included.
pub fn tool_calls(command: &str, tool: &Regex) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    tool_calls_at(command, tool, 0, &mut out);
    out
}

pub fn uses_tool(command: &str, tool: &Regex) -> bool {
    !tool_calls(command, tool).is_empty()
}

pub fn uses_cargo(command: &str) -> bool {
    uses_tool(command, &CARGO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broker_script_is_a_call_by_its_command_word() {
        let found = broker_calls("A=1 node scripts/broker/broker.mjs --x status && bash -c \"node wait.mjs abc\"");
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].script.as_str(), found[0].sub.as_str()), ("broker", "status"));
        assert_eq!((found[1].script.as_str(), found[1].words.clone()), ("wait", vec!["abc".to_string()]));
        assert!(broker_calls("q code \"wait.mjs\"").is_empty());
    }

    #[test]
    fn a_call_deeper_than_is_read_is_found_by_its_words() {
        let nested = |command: &str, deep: usize| (0..deep).fold(command.to_string(), |inner, _| format!("bash -c '{}'", inner.replace('\'', "''")));
        for deep in [1, WRAP_DEPTH as usize, WRAP_DEPTH as usize + 1, WRAP_DEPTH as usize + 3] {
            assert!(uses_cargo(&nested("cargo test", deep)), "{deep}");
            assert!(!uses_cargo(&nested("ls src", deep)), "{deep}");
            let calls = broker_calls(&nested("node scripts/broker/wait.mjs abc", deep));
            assert_eq!(calls.first().map(|call| (call.script.as_str(), call.sub.as_str())), Some(("wait", "abc")), "{deep}");
        }
    }

    #[test]
    fn cargo_is_found_at_a_command_word_only() {
        for command in ["cargo test", "cd x && FOO=1 CARGO.EXE t", "bash -c 'cargo build'"] {
            assert!(uses_cargo(command), "{command}");
        }
        for command in ["q code \"cargo test\"", "cargo-nextest run", "ls"] {
            assert!(!uses_cargo(command), "{command}");
        }
    }
}
