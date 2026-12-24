//! The one reader of a command's escapes and options. A form it does not model reads as unread, so a caller refuses.

use std::borrow::Cow;

use crate::shell_segments::dequoted;

/// True when the newline after `line` continues it. In doubt the answer is no: a line that may be a comment does not
/// continue, and joining it to the next would hide that one.
fn continues(line: &str, powershell: bool) -> bool {
    let commented = line.starts_with('#') || [" #", "\t#", ";#", "&#", "|#", "(#"].iter().any(|c| line.contains(c));
    if commented {
        return false;
    }
    if powershell {
        // Only a backtick standing alone continues; one glued to a word escapes into it.
        line.strip_suffix('`').is_some_and(|before| before.ends_with([' ', '\t']))
    } else {
        line.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
    }
}

/// The text with its continued lines joined: a backslash (a backtick under PowerShell) before a newline. Text holding a
/// heredoc is left as written, since a joined body line could take its terminator.
pub fn join_continued<'a>(text: &'a str, shell: &str) -> Cow<'a, str> {
    let powershell = shell == "powershell";
    let mark = if powershell { "`\n" } else { "\\\n" };
    if !text.contains(mark) || text.contains("<<") {
        return Cow::Borrowed(text);
    }
    let mut joined = String::with_capacity(text.len());
    let mut logical = 0;
    for line in text.split_inclusive('\n') {
        match line.strip_suffix('\n') {
            Some(body) if continues(&format!("{}{body}", &joined[logical..]), powershell) => {
                joined.push_str(&body[..body.len() - 1]);
            }
            _ => {
                joined.push_str(line);
                logical = joined.len();
            }
        }
    }
    Cow::Owned(joined)
}

/// The second reading of a command word, its escapes resolved (`r\m`, `` r`m ``); `None` when it holds none. A Windows
/// path reads differently this way, so a caller matches either reading.
pub fn unescaped(word: &str) -> Option<String> {
    word.contains(['\\', '`']).then(|| word.replace(['\\', '`'], ""))
}

/// What a shell or interpreter runs from its operands.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Operand {
    /// The command text; `None` when it runs none.
    pub text: Option<String>,
    /// An option or operand stood in a form not modelled: the caller refuses.
    pub unread: bool,
}

const LONG_SWITCHES: [&str; 16] = [
    "--norc", "--noprofile", "--posix", "--login", "--restricted", "--verbose", "--debugger", "--dump-strings",
    "--dump-po-strings", "--editing", "--noediting", "--help", "--version", "--pretty-print", "--wordexp",
    "--protected",
];
const LONG_WITH_VALUE: [&str; 2] = ["--rcfile", "--init-file"];

/// `-` then letters, one of them `c`.
pub fn is_c_cluster(word: &str) -> bool {
    word.strip_prefix('-').is_some_and(|l| l.contains('c') && l.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// The words as one command text, from `from` on. A blind cut keeps each word as written.
fn rest_of_line<S: AsRef<str>>(words: &[S], from: usize, blind: bool) -> String {
    let words = words.get(from..).unwrap_or_default().iter().map(AsRef::as_ref);
    let words: Vec<String> = words.map(|w| if blind { w.to_string() } else { dequoted(w) }).collect();
    words.join(" ")
}

/// The command string of `bash`, `sh` and their kin: `-` and `+` clusters, the values of `--rcfile`, `--init-file`, `-o`
/// and `-O`, then, when a `c` was seen, the first word that is no option.
pub fn shell_command<S: AsRef<str>>(words: &[S], blind: bool) -> Operand {
    let (mut i, mut saw_c, mut unread) = (0, false, false);
    while let Some(word) = words.get(i).map(AsRef::as_ref) {
        if word == "--" || word == "-" {
            i += 1;
            break;
        }
        let Some(letters) = word.strip_prefix(['-', '+']).filter(|l| !l.is_empty()) else { break };
        i += 1;
        if word.starts_with("--") {
            if LONG_WITH_VALUE.contains(&word) {
                i += 1;
            } else if !LONG_SWITCHES.contains(&word) {
                unread = true;
            }
            continue;
        }
        for letter in letters.chars() {
            match letter {
                'c' => saw_c = true,
                'o' | 'O' => i += 1,
                l if l.is_ascii_alphabetic() => {}
                _ => unread = true,
            }
        }
    }
    if !saw_c && unread {
        // An option not modelled may have taken a word that hid the `-c`.
        if let Some(at) = words.iter().position(|w| is_c_cluster(w.as_ref())) {
            saw_c = true;
            i = at + 1;
        }
    }
    if !saw_c {
        return Operand { text: None, unread };
    }
    match words.get(i) {
        Some(command) if blind => Operand { text: Some(rest_of_line(words, i, true)).filter(|_| !command.as_ref().is_empty()), unread },
        Some(command) => Operand { text: Some(dequoted(command.as_ref())), unread },
        None => Operand { text: None, unread: true },
    }
}

#[derive(Clone, Copy)]
enum Parameter {
    Switch,
    Value,
    Command,
    Encoded,
    File,
}

/// PowerShell takes any prefix of a parameter's name; the first that matches in this order wins.
const PARAMETERS: [(&str, Parameter); 25] = [
    ("command", Parameter::Command),
    ("encodedcommand", Parameter::Encoded),
    ("encodedarguments", Parameter::Value),
    ("executionpolicy", Parameter::Value),
    ("file", Parameter::File),
    ("help", Parameter::Switch),
    ("interactive", Parameter::Switch),
    ("inputformat", Parameter::Value),
    ("login", Parameter::Switch),
    ("mta", Parameter::Switch),
    ("noexit", Parameter::Switch),
    ("nologo", Parameter::Switch),
    ("noninteractive", Parameter::Switch),
    ("noprofile", Parameter::Switch),
    ("noprofileloadtime", Parameter::Switch),
    ("outputformat", Parameter::Value),
    ("settingsfile", Parameter::Value),
    ("sta", Parameter::Switch),
    ("version", Parameter::Value),
    ("windowstyle", Parameter::Value),
    ("workingdirectory", Parameter::Value),
    ("configurationname", Parameter::Value),
    ("custompipename", Parameter::Value),
    ("psconsolefile", Parameter::Value),
    ("sshservermode", Parameter::Switch),
];
const ALIASES: [(&str, Parameter); 5] = [
    ("ec", Parameter::Encoded),
    ("ep", Parameter::Value),
    ("wd", Parameter::Value),
    ("of", Parameter::Value),
    ("if", Parameter::Value),
];

/// The parameter a word names and the value glued to it by `:`; `None` for a positional word.
fn parameter(word: &str) -> Option<(Option<Parameter>, Option<&str>)> {
    let name = word.strip_prefix("--").or_else(|| word.strip_prefix(['-', '/']))?;
    let (name, value) = name.split_once(':').map_or((name, None), |(n, v)| (n, Some(v)));
    let letters = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic());
    // `/d/x.ps1` is a path, not a parameter.
    if word.starts_with('/') && !letters {
        return None;
    }
    let name = name.to_ascii_lowercase();
    let alias = ALIASES.iter().find(|(a, _)| *a == name);
    let found = alias.or_else(|| PARAMETERS.iter().find(|(full, _)| letters && full.starts_with(&name)));
    Some((found.map(|(_, kind)| *kind), value))
}

/// Standard base64 of a UTF-16LE command.
fn decoded(word: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let (mut bits, mut held) = (0u32, 0);
    for c in word.trim_end_matches('=').bytes() {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    if bytes.is_empty() || bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
    String::from_utf16(&units).ok()
}

/// The command of `powershell` and `pwsh`: `-Command` in any prefix takes the rest of the line, `-EncodedCommand` is
/// decoded, and the first positional word starts the command.
pub fn powershell_command<S: AsRef<str>>(words: &[S], blind: bool) -> Operand {
    let run = |text: String, unread: bool| Operand { text: Some(text), unread };
    let mut i = 0;
    let mut unread = false;
    while let Some(word) = words.get(i).map(AsRef::as_ref) {
        let Some((kind, glued)) = parameter(word) else {
            return run(rest_of_line(words, i, blind), unread);
        };
        match kind {
            Some(Parameter::Command) => {
                let rest = rest_of_line(words, i + 1, blind);
                return match glued {
                    Some(first) => run(format!("{} {rest}", dequoted(first)).trim_end().to_string(), unread),
                    None if i + 1 < words.len() => run(rest, unread),
                    None => Operand { text: None, unread: true },
                };
            }
            Some(Parameter::Encoded) => {
                let value = glued.or_else(|| words.get(i + 1).map(AsRef::as_ref)).unwrap_or_default();
                return match decoded(&dequoted(value)) {
                    Some(command) => run(command, unread),
                    None => run(value.to_string(), true),
                };
            }
            // A script runs; a later `-Command` is still read, as its own argument could be one.
            Some(Parameter::File) => {
                let later = words.iter().skip(i + 1).position(|w| {
                    w.as_ref().eq_ignore_ascii_case("-c") || w.as_ref().eq_ignore_ascii_case("-command")
                });
                return match later {
                    Some(at) => run(rest_of_line(words, i + at + 2, blind), unread),
                    None => Operand { text: None, unread },
                };
            }
            Some(Parameter::Value) => i += if glued.is_some() { 1 } else { 2 },
            Some(Parameter::Switch) => i += 1,
            None => {
                unread = true;
                i += 1;
            }
        }
    }
    Operand { text: None, unread }
}

/// Flags an interpreter may take before its script and still only run that file.
const SCRIPT_SWITCHES: [&str; 10] =
    ["-I", "-u", "-B", "-O", "-E", "-S", "-q", "--test", "--check", "--enable-source-maps"];

/// The script file an interpreter runs, `None` when an option before it may make it run something else (`-`, `-c`,
/// `-e`, `-m`, `-r`, any flag not modelled).
pub fn script_operand<S: AsRef<str>>(words: &[S]) -> Option<&str> {
    for word in words.iter().map(AsRef::as_ref) {
        if !word.starts_with('-') {
            return Some(word);
        }
        if !SCRIPT_SWITCHES.contains(&word) && !word.starts_with("--no-") && !word.starts_with("--trace-") {
            return None;
        }
    }
    None
}
