//! The command strings a command runs from its own operands: a shell's `-c` string, `eval`, `su -c`, every clause of a
//! `find -exec`, the remote command of `ssh`, the string of a `trap`, `builds --run`.

use crate::shell_options::{is_c_cluster, option_word, powershell_command, shell_command};
use crate::shell_segments::dequoted;

/// A command string and the shell it is written for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunText<'a> {
    pub text: String,
    pub shell: &'a str,
}

const SSH_VALUE_LETTERS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const BUILDS_RUN_FLAG: &str = "--run";

fn one_of(word: &str, names: &[&str]) -> bool {
    names.iter().any(|name| word.eq_ignore_ascii_case(name))
}

/// The strings a command runs, and whether an option or operand stood in a form not modelled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading<'a> {
    pub runs: Vec<RunText<'a>>,
    /// A caller refuses the command.
    pub unread: bool,
}

fn join<S: AsRef<str>>(words: &[S]) -> String {
    words.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ")
}

fn find_clauses<S: AsRef<str>>(rest: &[S]) -> Vec<String> {
    let is_exec = |w: &str| matches!(w, "-exec" | "-execdir" | "-ok" | "-okdir");
    let is_end = |w: &str| matches!(dequoted(w).as_str(), ";" | "\\;" | "+");
    (0..rest.len())
        .filter(|&i| is_exec(rest[i].as_ref()))
        .map(|i| {
            let end = (i + 1..rest.len()).find(|&j| is_end(rest[j].as_ref())).unwrap_or(rest.len());
            join(&rest[i + 1..end])
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshCall {
    /// The index of the host, the first non-option word.
    pub host: Option<usize>,
    pub letters: Vec<char>,
}

/// The words after `ssh` read as getopt reads them.
pub fn ssh_call<S: AsRef<str>>(rest: &[S]) -> SshCall {
    let mut letters = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let word = rest[i].as_ref();
        if !word.starts_with('-') || word == "-" {
            return SshCall { host: Some(i), letters };
        }
        let mut rest_of_word = word.chars().skip(1);
        while let Some(letter) = rest_of_word.next() {
            letters.push(letter);
            if SSH_VALUE_LETTERS.contains(letter) {
                if rest_of_word.next().is_none() {
                    i += 1;
                }
                break;
            }
        }
        i += 1;
    }
    SshCall { host: None, letters }
}

/// The index of the host in the words after `ssh`.
pub fn ssh_host_index<S: AsRef<str>>(rest: &[S]) -> Option<usize> {
    ssh_call(rest).host
}

/// The strings `name` runs from its operands `rest`. With `blind` (words cut on whitespace and quotes) a string operand
/// arrives as several words, so every word after the lead is taken.
pub fn runner_texts<'a, S: AsRef<str>>(name: &str, rest: &[S], shell: &'a str, blind: bool) -> Vec<RunText<'a>> {
    reading(name, rest, shell, blind).runs
}

/// [`runner_texts`] with whether the command line was read whole.
pub fn reading<'a, S: AsRef<str>>(name: &str, rest: &[S], shell: &'a str, blind: bool) -> Reading<'a> {
    let (operand, runs_in) = if one_of(name, &["bash", "sh", "zsh", "dash", "ksh", "ash"]) {
        (shell_command(rest, blind), "bash")
    } else if one_of(name, &["pwsh", "powershell"]) {
        (powershell_command(rest, blind), "powershell")
    } else {
        return Reading { runs: other_runs(name, rest, shell, blind), unread: false };
    };
    // An unread command still hands its operands over, so their text is judged.
    let text = operand.text.or_else(|| operand.unread.then(|| join(rest)));
    Reading { runs: text.map(|text| RunText { text, shell: runs_in }).into_iter().collect(), unread: operand.unread }
}

fn other_runs<'a, S: AsRef<str>>(name: &str, rest: &[S], shell: &'a str, blind: bool) -> Vec<RunText<'a>> {
    let whole = |words: &[S]| match words {
        [one] if !blind => dequoted(one.as_ref()),
        _ => join(words),
    };
    let bash = |text: String| vec![RunText { text, shell: "bash" }];
    if one_of(name, &["builds", "builds.cmd"]) {
        let flag = rest.iter().position(|w| w.as_ref() == BUILDS_RUN_FLAG);
        return match flag.filter(|at| at + 1 < rest.len()) {
            Some(at) if blind => bash(join(&rest[at + 1..])),
            Some(at) => bash(dequoted(rest[at + 1].as_ref())),
            None => Vec::new(),
        };
    }
    if name.eq_ignore_ascii_case("find") {
        return find_clauses(rest).into_iter().map(|text| RunText { text, shell }).collect();
    }
    if name.eq_ignore_ascii_case("ssh") {
        let operands = ssh_host_index(rest).map_or(&rest[..0], |host| &rest[host + 1..]);
        return if operands.is_empty() { Vec::new() } else { bash(whole(operands)) };
    }
    if name.eq_ignore_ascii_case("trap") {
        let is_flag = |w: &str| {
            w == "--" || w.strip_prefix('-').is_some_and(|l| !l.is_empty() && l.bytes().all(|b| b == b'l' || b == b'p'))
        };
        let operands: Vec<&str> = rest.iter().map(AsRef::as_ref).filter(|w| !is_flag(w)).collect();
        return match operands.first() {
            Some(_) if blind => bash(operands.join(" ")),
            Some(first) => bash(dequoted(first)),
            None => Vec::new(),
        };
    }
    if one_of(name, &["su", "runuser"]) {
        let flags: Vec<String> = rest.iter().map(|w| option_word(w.as_ref())).collect();
        if let Some(glued) = flags.iter().find_map(|w| w.strip_prefix("--command=")) {
            return bash(dequoted(glued));
        }
        let flag = flags.iter().position(|w| w == "--command" || is_c_cluster(w));
        return match flag.filter(|at| at + 1 < rest.len()) {
            Some(at) => bash(whole(&rest[at + 1..if blind { rest.len() } else { at + 2 }])),
            None => Vec::new(),
        };
    }
    if !name.eq_ignore_ascii_case("eval") {
        return Vec::new();
    }
    let text =
        if blind { join(rest) } else { rest.iter().map(|w| dequoted(w.as_ref())).collect::<Vec<_>>().join(" ") };
    vec![RunText { text, shell }]
}
