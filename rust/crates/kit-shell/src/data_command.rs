//! Whether a shell command is one whose quoted arguments and stdin are data, never code. Words are one command's words,
//! env assignments allowed up front.

use crate::shell_options::script_operand;

const DATA_TOOLS: &[&str] =
    &["git", "gh", "cat", "tee", "t", "cap", "rem", "q", "wc", "sort", "jq", "echo", "printf", "cd", "head", "tail"];
const SCRIPT_RUNNERS: [&str; 4] = ["node", "python", "python3", "py"];
const INLINE_RUNNERS: [&str; 6] = ["node", "python", "python3", "py", "deno", "bun"];
const INLINE_FLAGS: [&str; 5] = ["-e", "--eval", "-p", "--print", "-c"];
const SCRIPT_EXTENSIONS: [&str; 4] = [".js", ".mjs", ".cjs", ".py"];

fn one_of(word: &str, names: &[&str]) -> bool {
    names.iter().any(|name| word.eq_ignore_ascii_case(name))
}

/// `name` or `name.exe` for one of `names`.
fn runner(word: &str, names: &[&str]) -> bool {
    let bytes = word.as_bytes();
    let cut = bytes.len().saturating_sub(4);
    let bare = if bytes.len() > 4 && bytes[cut..].eq_ignore_ascii_case(b".exe") { &word[..cut] } else { word };
    one_of(bare, names)
}

/// `[A-Za-z_][A-Za-z0-9_]*=` at the start of the word.
pub fn is_env_assignment(word: &str) -> bool {
    let name = word.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    name > 0 && !word.as_bytes()[0].is_ascii_digit() && word.as_bytes().get(name) == Some(&b'=')
}

/// The last path part of a word, one quote at either end removed.
pub fn base_name(word: &str) -> String {
    let word = word.strip_prefix(['"', '\'']).unwrap_or(word);
    let word = word.strip_suffix(['"', '\'']).unwrap_or(word);
    word.rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

fn command_at<S: AsRef<str>>(words: &[S]) -> Option<usize> {
    words.iter().position(|w| !is_env_assignment(w.as_ref()))
}

/// True for an interpreter run with its program inline (`node -e "..."`, `python -c "..."`).
pub fn is_inline_code<S: AsRef<str>>(words: &[S]) -> bool {
    command_at(words).is_some_and(|at| {
        runner(&base_name(words[at].as_ref()), &INLINE_RUNNERS)
            && words[at + 1..].iter().any(|w| INLINE_FLAGS.contains(&w.as_ref()))
    })
}

pub fn is_data_command<S: AsRef<str>>(words: &[S]) -> bool {
    let Some(at) = command_at(words) else { return false };
    let tool = base_name(words[at].as_ref());
    if one_of(&tool, DATA_TOOLS) {
        return true;
    }
    if !runner(&tool, &SCRIPT_RUNNERS) {
        return false;
    }
    script_operand(&words[at + 1..]).is_some_and(|script| {
        let name = base_name(script).to_ascii_lowercase();
        SCRIPT_EXTENSIONS.iter().any(|ext| name.ends_with(ext))
    })
}
