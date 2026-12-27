//! A bash line whose double-quoted texts hold substitutions with quotes of their own, written for judging: no quote
//! stands inside another, and the commands of every substitution follow the command that holds it. `echo "a $(b "c")"`
//! becomes `echo "a "$(b "c")"" ; (b "c"` and a line with `)`, so each command is a segment, in the loop and folder it runs in. The line is
//! never run. It fails closed: a construct that could end a quote or a substitution elsewhere (a heredoc, a comment, a
//! backtick, a `case`, a `$'` string, a quote in `${}`), one left open and nesting past [`MOST_LEVELS`] give no line.

/// Each level repeats what it holds.
const MOST_LEVELS: usize = 5;

struct Reader<'a> {
    rest: &'a str,
    /// The character before `rest`; `None` at the start.
    before: Option<char>,
    out: String,
    level: usize,
}

fn starts_word(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '('))
}

impl Reader<'_> {
    /// Copies `bytes` of the text; the caller names a length that ends at a character.
    fn copy(&mut self, bytes: usize) {
        let (taken, rest) = self.rest.split_at(bytes);
        self.out.push_str(taken);
        self.before = taken.chars().next_back().or(self.before);
        self.rest = rest;
    }

    fn copy_char(&mut self) -> Option<()> {
        self.copy(self.rest.chars().next()?.len_utf8());
        Some(())
    }

    /// Copies a backslash with what it escapes.
    fn copy_escaped(&mut self) -> Option<()> {
        self.copy(1);
        self.copy_char()?;
        // An escaped character starts no word and opens nothing with what follows.
        self.before = Some('\\');
        Some(())
    }

    /// Copies a `${...}` that holds nothing but plain text.
    fn copy_parameter(&mut self) -> Option<()> {
        let end = self.rest.find('}')?;
        let plain = !self.rest[2..end].contains(['"', '\'', '`', '\\', '$', '{']);
        plain.then(|| self.copy(end + 1))
    }

    /// Copies the `$(...)` that opens here and gives its commands.
    fn copy_substitution(&mut self) -> Option<String> {
        self.copy(2);
        let from = self.out.len();
        self.nested()?;
        Some(self.out[from..self.out.len() - 1].to_string())
    }

    fn nested(&mut self) -> Option<()> {
        self.level += 1;
        let read = (self.level <= MOST_LEVELS).then(|| self.commands(true)).flatten();
        self.level -= 1;
        read
    }

    /// Whether an operator stands here, not a part of a redirection.
    fn ends_command(&self, next: char) -> bool {
        let redirects = matches!(self.before, Some('>' | '<'));
        match next {
            ';' | '\n' | ')' => true,
            '|' => !redirects,
            '&' => !redirects && !self.rest.starts_with("&>"),
            _ => false,
        }
    }

    /// Writes the commands of the substitutions the command before held, the closer on a line of its own so that it is
    /// no word of the last one.
    fn write_held(&mut self, held: &mut Vec<String>) {
        for commands in held.drain(..) {
            self.out.push_str(&format!(" ; ({commands}\n)"));
        }
    }

    /// Reads commands: to the end of the line, or past the `)` that closes them when `nested`.
    fn commands(&mut self, nested: bool) -> Option<()> {
        let mut held = Vec::new();
        loop {
            let Some(next) = self.rest.chars().next() else {
                self.write_held(&mut held);
                return (!nested).then_some(());
            };
            let after_word = self.rest.strip_prefix("case").map(|rest| rest.chars().next().is_none_or(char::is_whitespace));
            if starts_word(self.before) && (next == '#' || after_word == Some(true)) {
                return None;
            }
            if self.ends_command(next) {
                self.write_held(&mut held);
            }
            match next {
                '\\' => self.copy_escaped()?,
                '`' => return None,
                '\'' | '"' if self.before == Some('$') => return None,
                '\'' => {
                    let end = self.rest[1..].find('\'')?;
                    self.copy(end + 2);
                }
                '"' => self.double_quoted(&mut held)?,
                '$' if self.rest.starts_with("$$") => {
                    self.copy(2);
                    self.before = Some('\\');
                }
                '$' if self.rest.starts_with("${") => self.copy_parameter()?,
                '$' | '<' | '>' if self.rest[1..].starts_with('(') => held.push(self.copy_substitution()?),
                '<' if self.rest.starts_with("<<<") => self.copy(3),
                '<' if self.rest.starts_with("<<") => return None,
                '(' => {
                    self.copy(1);
                    self.nested()?;
                }
                ')' if nested => {
                    self.copy(1);
                    return Some(());
                }
                ')' => return None,
                _ => self.copy_char()?,
            }
        }
    }

    /// Reads a double-quoted text, closing the quote around each substitution in it.
    fn double_quoted(&mut self, held: &mut Vec<String>) -> Option<()> {
        self.copy(1);
        loop {
            match self.rest.chars().next()? {
                '"' => {
                    self.copy(1);
                    return Some(());
                }
                '\\' => self.copy_escaped()?,
                '`' => return None,
                '$' if self.rest.starts_with("$$") => self.copy(2),
                '$' if self.rest.starts_with("${") => self.copy_parameter()?,
                '$' if self.rest.starts_with("$(") => {
                    self.out.push('"');
                    held.push(self.copy_substitution()?);
                    self.out.push('"');
                }
                _ => self.copy_char()?,
            }
        }
    }
}

/// The line to judge in place of `line`, `None` when it cannot be read for certain.
pub fn unnested(line: &str) -> Option<String> {
    let mut reader = Reader { rest: line, before: None, out: String::new(), level: 0 };
    reader.commands(false)?;
    Some(reader.out)
}

#[cfg(test)]
mod tests {
    use super::unnested;

    #[test]
    fn a_substitution_is_lifted_out_of_its_quotes_and_its_commands_follow() {
        for (line, lifted) in [
            (r#"echo "a $(b "c d") e" 2>&1 | wc"#, "echo \"a \"$(b \"c d\")\" e\" 2>&1  ; (b \"c d\"\n)| wc"),
            (
                r#"do echo "$(a "$(b "c")")"; done"#,
                "do echo \"\"$(a \"\"$(b \"c\")\"\" ; (b \"c\"\n))\"\" ; (a \"\"$(b \"c\")\"\" ; (b \"c\"\n)\n); done",
            ),
            ("for f in $(ls x); do y; done", "for f in $(ls x) ; (ls x\n); do y; done"),
            (r#"echo "${x} \" $(q ')"')""#, "echo \"${x} \\\" \"$(q ')\"')\"\" ; (q ')\"'\n)"),
            (r#"echo "$$(b)" 'it "$(is"'"#, r#"echo "$$(b)" 'it "$(is"'"#),
            ("grep -E 'a|b' x", "grep -E 'a|b' x"),
        ] {
            assert_eq!(unnested(line).as_deref(), Some(lifted), "{line}");
        }
    }

    #[test]
    fn a_line_that_could_be_read_two_ways_gives_none() {
        let deep = format!("echo {}x{}", "\"$(echo ".repeat(9), ")\"".repeat(9));
        for line in [
            r#"echo "$(b "c")"#,
            r#"echo "$(b "c)""#,
            r#"echo "$(case x in x) echo ")";; esac)""#,
            "echo \"$(b # it's \")\"\n\")\"",
            "echo \"$(cat <<E\n)\"\nE\n)\"",
            r#"echo "$(b `c "d"`)""#,
            r#"echo "$(b $'\'' "c")""#,
            r#"echo "${x:-"$(b)"}""#,
            r#"echo "a") "$(b "c")""#,
            &deep,
        ] {
            assert_eq!(unnested(line), None, "{line}");
        }
    }
}
