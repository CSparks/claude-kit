//! What the arguments of bash, sh, zsh, dash or ksh ask the shell to run.
//!
//! Options end at the first word that is no option, or at `--` or `-`. `-o NAME`, `-O NAME` (also inside a cluster),
//! `--rcfile FILE` and `--init-file FILE` take the next word; `-c` and `-s` count only before the script.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invocation {
    /// `-c` stands among the options: the first operand is a command string, never a script file.
    pub inline: bool,
    /// `-s` stands among the options: the shell reads its commands from standard input.
    pub stdin: bool,
    /// The first operand after the options.
    pub script: Option<String>,
    /// An option the scan cannot place, or one that wants a value and has none.
    pub broken: bool,
}

/// `words`: the arguments after the shell's name, unquoted.
pub fn shell_invocation<S: AsRef<str>>(words: &[S]) -> Invocation {
    let mut found = Invocation::default();
    let mut at = 0;
    while at < words.len() {
        let word = words[at].as_ref();
        if word == "--" || word == "-" {
            at += 1;
            break;
        }
        if word == "--rcfile" || word == "--init-file" {
            at += 2;
            continue;
        }
        if is_long_option(word) {
            at += 1;
            continue;
        }
        if let Some((sign, letters)) = short_cluster(word) {
            found.inline |= sign == '-' && letters.contains('c');
            found.stdin |= sign == '-' && letters.contains('s');
            at += 1 + letters.chars().filter(|&letter| letter == 'o' || letter == 'O').count();
            continue;
        }
        if word.starts_with(['-', '+']) {
            found.broken = true;
            return found;
        }
        break;
    }
    if at > words.len() {
        found.broken = true;
    }
    found.script = words.get(at).map(|word| word.as_ref().to_string());
    found
}

/// `^--[\w-]+(?:=.*)?$`.
fn is_long_option(word: &str) -> bool {
    let Some(rest) = word.strip_prefix("--") else { return false };
    let (name, value) = rest.split_once('=').map_or((rest, ""), |(name, value)| (name, value));
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !value.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// `^([-+])([A-Za-z]+)$`.
fn short_cluster(word: &str) -> Option<(char, &str)> {
    let sign = word.chars().next().filter(|&c| c == '-' || c == '+')?;
    let letters = &word[1..];
    (!letters.is_empty() && letters.bytes().all(|b| b.is_ascii_alphabetic())).then_some((sign, letters))
}
