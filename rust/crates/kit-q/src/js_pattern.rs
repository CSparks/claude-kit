//! A JavaScript regular expression, without the `u` flag, written in the dialect of the Rust engines.
//!
//! Callers type patterns in JavaScript's dialect, so its rules hold: `\w`, `\d` and `\b` are ASCII, `{` that opens no
//! quantifier is a brace, an unknown escape is the character itself.

mod class;
mod escape;

use kit_base::jstext::SPACE_CLASS;

/// Why a pattern has no Rust form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// JavaScript refuses it too.
    Invalid,
    /// JavaScript takes it; no Rust engine here does.
    Beyond,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub ignore_case: bool,
    /// The flags `m` and `s`: `^` and `$` match at each line, `.` matches a newline.
    pub multiline: bool,
}

/// A pattern for one of the two engines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Translated {
    pub source: String,
    /// It looks around or back, which only the backtracking engine can.
    pub looks: bool,
}

const WORD: &str = "[0-9A-Za-z_]";
const ANY: &str = r"[\s\S]";
const NOTHING: &str = r"[^\s\S]";
const LINE_END: &str = r"\n\r\x{2028}\x{2029}";
/// What Rust reads as more than the character itself.
const SPECIAL: &str = r"\.+*?()|[]{}^$";

type Step = Result<(), Refused>;

struct Reader {
    chars: Vec<char>,
    at: usize,
    out: String,
    options: Options,
    looks: bool,
    /// The capture groups of the whole pattern, by their names.
    groups: Vec<Option<String>>,
    depth: usize,
}

/// Groups nested deeper than this are refused before the reader runs out of stack.
const MAX_DEPTH: usize = 200;

pub fn translate(source: &str, options: Options) -> Result<Translated, Refused> {
    let read = |looks: bool| {
        let chars: Vec<char> = source.chars().collect();
        let groups = capture_groups(&chars);
        let mut reader = Reader { chars, at: 0, out: String::new(), options, looks, groups, depth: 0 };
        reader.alternatives()?;
        if reader.at < reader.chars.len() {
            return Err(Refused::Invalid);
        }
        Ok(Translated { source: reader.out, looks: reader.looks })
    };
    let plain = read(false)?;
    if plain.looks { read(true) } else { Ok(plain) }
}

/// The name, if any, of each capture group in order.
fn capture_groups(chars: &[char]) -> Vec<Option<String>> {
    let mut groups = Vec::new();
    let mut in_class = false;
    let mut at = 0;
    while at < chars.len() {
        match chars[at] {
            '\\' => at += 1,
            '[' => in_class = true,
            ']' => in_class = false,
            '(' if !in_class && chars.get(at + 1) != Some(&'?') => groups.push(None),
            '(' if !in_class && chars.get(at + 2) == Some(&'<') && !matches!(chars.get(at + 3), Some('=' | '!')) => {
                groups.push(Some(chars[at + 3..].iter().take_while(|c| **c != '>').collect()));
            }
            _ => {}
        }
        at += 1;
    }
    groups
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn take(&mut self, text: &str) -> bool {
        let found = text.chars().enumerate().all(|(i, c)| self.chars.get(self.at + i) == Some(&c));
        if found {
            self.at += text.chars().count();
        }
        found
    }

    fn literal(&mut self, c: char) {
        if SPECIAL.contains(c) {
            self.out.push('\\');
        }
        self.out.push(c);
    }

    fn alternatives(&mut self) -> Step {
        while let Some(c) = self.peek() {
            match c {
                ')' => return Ok(()),
                '|' => {
                    self.at += 1;
                    self.out.push('|');
                }
                _ => self.term()?,
            }
        }
        Ok(())
    }

    fn term(&mut self) -> Step {
        let Some(c) = self.peek() else { return Ok(()) };
        self.at += 1;
        match c {
            '^' | '$' => {
                self.out.push_str(self.line_edge(c));
                return Ok(());
            }
            '*' | '+' | '?' => return Err(Refused::Invalid),
            '{' if self.braces(self.at).is_some() => return Err(Refused::Invalid),
            '(' => self.group()?,
            '[' => self.class()?,
            '.' if self.options.multiline => self.out.push_str(ANY),
            '.' => self.out.push_str(&format!("[^{LINE_END}]")),
            '\\' => {
                if self.escape()? {
                    return Ok(());
                }
            }
            _ => self.literal(c),
        }
        self.quantifier()
    }

    fn line_edge(&self, c: char) -> &'static str {
        match (c, self.options.multiline, self.looks) {
            ('^', false, _) => r"\A",
            (_, false, _) => r"\z",
            ('^', true, false) => "(?mR:^)",
            (_, true, false) => "(?mR:$)",
            ('^', true, true) => r"(?<![^\n\r\x{2028}\x{2029}])",
            (_, true, true) => r"(?![^\n\r\x{2028}\x{2029}])",
        }
    }

    fn group(&mut self) -> Step {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Refused::Beyond);
        }
        if self.take("?") {
            let open = ["<=", "<!", ":", "=", "!", "i:", "-i:"].into_iter().find(|open| self.take(open));
            match open {
                Some(open) => {
                    self.looks |= matches!(open, "=" | "!" | "<=" | "<!");
                    self.out.push_str("(?");
                    self.out.push_str(open);
                }
                None if self.take("<") => {
                    let name: String = self.chars[self.at..].iter().take_while(|c| **c != '>').collect();
                    self.at += name.chars().count();
                    if name.is_empty() || !self.take(">") || !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '$')) {
                        return Err(Refused::Invalid);
                    }
                    self.out.push('(');
                }
                // Other flags of a group: `(?s:`, `(?m:`.
                None => {
                    let after = self.chars[self.at..].iter().find(|c| !matches!(c, 's' | 'm' | 'i' | '-'));
                    return Err(if after == Some(&':') { Refused::Beyond } else { Refused::Invalid });
                }
            }
        } else {
            self.out.push('(');
        }
        self.alternatives()?;
        if !self.take(")") {
            return Err(Refused::Invalid);
        }
        self.out.push(')');
        self.depth -= 1;
        Ok(())
    }

    /// The quantifier in braces whose text starts at `at`: its least and most, and where it ends.
    fn braces(&self, at: usize) -> Option<(String, Option<String>, usize)> {
        let digits = |from: usize| -> String { self.chars.get(from..).unwrap_or_default().iter().take_while(|c| c.is_ascii_digit()).collect() };
        let least = digits(at);
        let mut end = at + least.len();
        if least.is_empty() {
            return None;
        }
        let mut most = Some(least.clone());
        if self.chars.get(end) == Some(&',') {
            let text = digits(end + 1);
            end += 1 + text.len();
            most = (!text.is_empty()).then_some(text);
        }
        (self.chars.get(end) == Some(&'}')).then_some((least, most, end + 1))
    }

    fn quantifier(&mut self) -> Step {
        match self.peek() {
            Some(c @ ('*' | '+' | '?')) => {
                self.at += 1;
                self.out.push(c);
            }
            Some('{') => {
                let Some((least, most, end)) = self.braces(self.at + 1) else { return Ok(()) };
                let count = |text: &str| text.parse::<u32>().map_err(|_| Refused::Beyond);
                self.at = end;
                match &most {
                    Some(most) if count(most)? < count(&least)? => return Err(Refused::Invalid),
                    Some(most) => self.out.push_str(&format!("{{{},{}}}", count(&least)?, count(most)?)),
                    None => self.out.push_str(&format!("{{{},}}", count(&least)?)),
                }
            }
            _ => return Ok(()),
        }
        if self.take("?") {
            self.out.push('?');
        }
        Ok(())
    }
}

/// The class a letter names, for `\d` and its like, as a set of its own.
fn named_set(letter: char) -> Option<String> {
    Some(match letter {
        'd' => "[0-9]".to_string(),
        'D' => "[^0-9]".to_string(),
        'w' => WORD.to_string(),
        'W' => "[^0-9A-Za-z_]".to_string(),
        's' => format!("[{SPACE_CLASS}]"),
        'S' => format!("[^{SPACE_CLASS}]"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
