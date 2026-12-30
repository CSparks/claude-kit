//! A second reading of a command line, with each `kit <command> …` as `<command> …`: the kit's program runs the command its
//! first operand names, and the checks know `claims`, `t` and `builds` by those names.
//!
//! [`second_reading`] never stands for the line that was sent. A check judges that line whole and this reading besides, and
//! only a refusal of the reading counts (`hook_core::readings`), so a line misread here is refused too often at worst.
//! Whatever is called `kit` is read as the kit's program, wherever it lies.
//!
//! Where `kit` may be an operand (`xargs -0 rm ./kit t`), or its word or options run something themselves, the text stays
//! and the command it might be is added as a line of its own.

mod words;

use std::ops::Range;

use words::{assignment, is_number, name_of, program, runs_something, spans, variable_assignment, word_end, Program, Quoting};

/// Commands that run the command after their own options.
pub const WRAPPERS: &[&str] = &[
    "sudo", "doas", "env", "command", "exec", "nohup", "time", "nice", "ionice", "timeout", "stdbuf", "xargs",
    "builtin", "setsid", "unbuffer",
];
const STARTERS: &[&str] = &["call", "start", "start-process", "return", ".", "winpty"];
/// Commands that run a quoted operand as a command line.
const TEXT_RUNNERS: &[&str] = &[
    "bash", "sh", "zsh", "dash", "ksh", "ash", "powershell", "pwsh", "cmd", "eval", "iex", "invoke-expression",
    "invoke-command", "builds", "ssh", "wsl", "su", "runuser", "trap", "watch",
];
const KEYWORDS: &[&str] = &["!", "if", "then", "else", "elif", "do", "while", "until"];
const EXEC_FLAGS: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];
/// A `cmd` switch: `/c`, `/s`.
const SWITCH_LENGTH: usize = 2;
const MAX_NESTING: usize = 8;

fn is_space(c: char) -> bool {
    c.is_whitespace()
}

/// What may stand at the place read.
#[derive(Clone, Copy, Default)]
struct Place {
    /// A command word may.
    open: bool,
    /// It could be an operand as well.
    unsure: bool,
    wrapped: bool,
    /// The word before was an option of a wrapper, which may take this one as its value.
    after_flag: bool,
    /// The word before was a redirection sign alone.
    target: bool,
    runs_text: bool,
}

impl Place {
    const START: Place = Place { open: true, unsure: false, wrapped: false, after_flag: false, target: false, runs_text: false };

    fn after(mut self, word: &str) -> Place {
        let name = name_of(word);
        let name = name.as_str();
        let runs_text = TEXT_RUNNERS.contains(&name);
        self.runs_text |= runs_text;
        if std::mem::take(&mut self.target) {
            return self;
        }
        if EXEC_FLAGS.contains(&word) || matches!(word, "=" | "+=") {
            return Place { open: true, unsure: false, ..self };
        }
        if !self.open {
            return self;
        }
        let after_flag = std::mem::take(&mut self.after_flag);
        let redirect = word.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(['<', '>']);
        if redirect {
            self.target = word.ends_with(['<', '>']);
        } else if runs_text || WRAPPERS.contains(&name) || STARTERS.contains(&name) {
            self.wrapped = true;
        } else if self.wrapped && word.starts_with('-') {
            self.after_flag = word != "--";
            self.unsure |= self.after_flag;
        } else {
            let is_switch = self.wrapped && word.starts_with('/') && word.len() == SWITCH_LENGTH;
            self.open = after_flag || is_switch || KEYWORDS.contains(&name) || is_number(word) || assignment(word).is_some();
        }
        self
    }
}

struct Reader<'a> {
    text: &'a str,
    quoting: Quoting,
    /// In the order of the text, none inside another.
    cuts: Vec<(Range<usize>, &'static str)>,
    /// Commands that may be run, as lines of their own.
    added: Vec<String>,
    programs: Vec<String>,
    /// Variables that hold the kit's program.
    named: Vec<String>,
}

impl Reader<'_> {
    /// The byte length of an escaped line end at `at`.
    fn continuation(&self, at: usize) -> usize {
        let Some(rest) = self.text[at..].strip_prefix(['\\', '`', '^']) else { return 0 };
        if rest.starts_with('\n') { 1 + "\n".len() } else if rest.starts_with("\r\n") { 1 + "\r\n".len() } else { 0 }
    }

    /// Where the next word of the same command starts, `None` when the command ends here.
    fn next_word(&self, mut at: usize, end: usize) -> Option<usize> {
        while at < end {
            let c = self.text[at..].chars().next()?;
            let joined = self.continuation(at);
            if joined > 0 {
                at += joined;
            } else if is_space(c) && c != '\n' {
                at += c.len_utf8();
            } else {
                return (!matches!(c, '\n' | ';' | '|' | '&' | ')' | '`')).then_some(at);
            }
        }
        None
    }

    fn word(&self, at: usize, end: usize) -> &str {
        &self.text[at..word_end(self.text, at, end, self.quoting, false)]
    }

    /// The end of the program word at `at`, what it is and its path, or the variable that holds it.
    fn program_at(&self, at: usize, end: usize) -> Option<(usize, Program, String)> {
        // A backtick inside a word is an escape in PowerShell and opens a substitution in bash.
        [true, false].into_iter().find_map(|escapes| {
            let close = word_end(self.text, at, end, self.quoting, escapes);
            let word = &self.text[at..close];
            let held = word.trim_matches(['"', '\'']).trim_matches(['$', '{', '}', '%']);
            let by_variable = word.contains(['$', '%']) && self.named.iter().any(|name| name.eq_ignore_ascii_case(held));
            program(word).or_else(|| by_variable.then(|| (Program::Kit, format!("${held}/")))).map(|(found, path)| (close, found, path))
        })
    }

    /// Past the options `kit-build` takes before the name of its command.
    fn past_options(&self, mut at: usize, end: usize) -> Option<usize> {
        loop {
            let word = self.word(at, end);
            if !word.starts_with("--") {
                return Some(at);
            }
            let takes_value = matches!(word, "--kit" | "--node");
            at = self.next_word(at + word.len(), end)?;
            if takes_value {
                at = self.next_word(at + self.word(at, end).len(), end)?;
            }
        }
    }

    /// Reads the program word at `at`; answers where reading goes on when it was taken out.
    fn take(&mut self, at: usize, end: usize, place: Place) -> Option<usize> {
        let (close, found, path) = self.program_at(at, end)?;
        let mut next = self.next_word(close, end)?;
        if found == Program::Build {
            next = self.past_options(next, end)?;
        }
        self.programs.push(path);
        let stands_for = if found == Program::Search { "q " } else { "" };
        // A quoted text with a space is a path, or the command line a shell is given.
        let is_text = place.runs_text && self.text[at..close].contains(is_space);
        // Read without its quotes, a word ends inside `$(`.
        let cut_and_next = &self.text[at..next + self.text[next..].chars().next().map_or(0, char::len_utf8)];
        if place.unsure || is_text || runs_something(cut_and_next) {
            let line = self.text[next..end].lines().next().unwrap_or_default();
            self.added.push(format!("{stands_for}{line}"));
            return None;
        }
        self.cuts.push((at..next, stands_for));
        Some(next)
    }

    fn scan(&mut self, span: Range<usize>, depth: usize) {
        let end = span.end;
        let mut at = span.start;
        let mut place = Place::START;
        let mut variable: Option<String> = None;
        while at < end {
            let Some(c) = self.text[at..end].chars().next() else { return };
            let joined = self.continuation(at);
            if joined > 0 {
                at += joined;
                continue;
            }
            let opens_block = c == '{' && !self.text[at + 1..end].starts_with('}');
            if matches!(c, '\n' | ';' | '|' | '&' | '(' | ')' | '`') || opens_block {
                place = Place { unsure: c == ')', ..Place::START };
                variable = None;
                at += 1;
                continue;
            }
            if is_space(c) {
                at += c.len_utf8();
                continue;
            }
            if let Some((name, length)) = variable_assignment(&self.text[at..end]).filter(|_| place.open) {
                variable = Some(name.to_string());
                at += length;
                continue;
            }
            if place.open {
                if let Some(next) = self.take(at, end, place) {
                    at = next;
                    continue;
                }
            }
            let close = word_end(self.text, at, end, self.quoting, false).max(at + c.len_utf8());
            let word = &self.text[at..close];
            let held = assignment(word).map(|(name, value)| (name.to_string(), value)).or(variable.take().map(|name| (name, word)));
            if let Some((name, value)) = held {
                if program(value).is_some_and(|(found, _)| found == Program::Kit) {
                    self.named.push(name);
                }
            }
            place = place.after(word);
            if depth < MAX_NESTING && self.quoting == Quoting::Read {
                for body in spans(self.text, at..close, place.runs_text) {
                    self.scan(body, depth + 1);
                }
            }
            at = close;
        }
    }
}

/// `text` read once, and the programs that were read as the kit's; `None` where the reading is the text.
fn read(text: &str, quoting: Quoting) -> Option<(String, Vec<String>)> {
    let mut reader = Reader { text, quoting, cuts: Vec::new(), added: Vec::new(), programs: Vec::new(), named: Vec::new() };
    reader.scan(0..text.len(), 0);
    // Without its quotes a text is prose as well, so only what leads a command there counts.
    let mut added = if quoting == Quoting::Read { reader.added } else { Vec::new() };
    added.retain(|line| !text.lines().any(|have| have == line));
    if reader.cuts.is_empty() && added.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (cut, stands_for) in reader.cuts {
        out.push_str(&text[from..cut.start]);
        out.push_str(stands_for);
        from = cut.end;
    }
    out.push_str(&text[from..]);
    for line in added {
        out.push('\n');
        out.push_str(&line);
    }
    Some((out, reader.programs))
}

/// A line by the names of the kit's commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub text: String,
    /// The path of each program read as the kit's, as written.
    pub programs: Vec<String>,
}

/// The second reading of a Bash, PowerShell or `cmd` line; `None` where no `kit` leads a command.
pub fn second_reading(command: &str) -> Option<Reading> {
    let plain: String = command.chars().filter(|c| !matches!(c, '"' | '\'' | '\\' | '`' | '^')).collect();
    if !plain.to_ascii_lowercase().contains("kit") {
        return None;
    }
    let mut found: Option<Reading> = None;
    let mut again = |quoting| {
        let text = found.as_ref().map_or(command, |reading| reading.text.as_str());
        let Some((text, programs)) = read(text, quoting) else { return false };
        let mut before = found.take().map_or_else(Vec::new, |reading| reading.programs);
        before.extend(programs);
        found = Some(Reading { text, programs: before });
        true
    };
    // A line added by one reading may hold a `kit` itself.
    for _ in 0..MAX_NESTING {
        if !again(Quoting::Read) {
            break;
        }
    }
    // An apostrophe in a heredoc shifts every quote after it, so the line is read once more without them.
    again(Quoting::Ignored);
    found
}

#[cfg(test)]
mod tests;
