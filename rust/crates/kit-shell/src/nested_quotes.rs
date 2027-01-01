//! A bash line whose double-quoted texts hold substitutions with quotes of their own, written for judging: no quote
//! stands inside another, and the commands of every substitution follow the command that holds it. `echo "a $(b "c")"`
//! becomes `echo "a "$(b "c")"" ; (b "c"` and a line with `)`, so each command is a segment, in the loop and folder it runs in. The line is
//! never run. A backtick substitution is written as the `$(...)` it equals. It fails closed: a construct that could end a
//! quote or a substitution elsewhere (a heredoc, a quote in `${}`), one left open and nesting past [`MOST_LEVELS`] give no
//! line. Comments, `case` statements and `$'` strings are such constructs for [`unnested`]; [`unnested_lines`] reads them.

mod rewritten;

/// Each level repeats what it holds.
const MOST_LEVELS: usize = 5;

/// The lines written for judging, and how many bytes of the text they stand for.
#[derive(Clone, Copy, Default)]
struct Kept {
    written: usize,
    read: usize,
}

struct Reader<'a> {
    rest: &'a str,
    /// The character before `rest`; `None` at the start.
    before: Option<char>,
    out: String,
    level: usize,
    /// How many of the levels are `case` statements.
    cases: usize,
    /// A comment is left out, where it is plain that it ends no quote or substitution, and what [`rewritten`] names is
    /// written anew.
    rewrites: bool,
    /// Up to the last newline that stands in no command.
    kept: Kept,
}

/// Where a run of commands ends.
#[derive(Clone, Copy, PartialEq)]
enum Ends {
    Text,
    Bracket,
    /// At the end of one arm of a `case` statement.
    Arm,
}

fn starts_word(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '('))
}

/// The text between the backtick `text` starts with and the one that closes it, its escapes undone as bash does before it
/// runs it (`\"` too inside double quotes), and the length read. `None` when none closes it.
fn backtick_body(text: &str, quoted: bool) -> Option<(String, usize)> {
    let mut body = String::new();
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '`' => return Some((body, at + 1)),
            '\\' => {
                let (_, escaped) = chars.next()?;
                if !(matches!(escaped, '`' | '\\' | '$') || quoted && escaped == '"') {
                    body.push('\\');
                }
                body.push(escaped);
            }
            _ => body.push(c),
        }
    }
    None
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, level: usize, rewrites: bool) -> Self {
        Reader { rest: text, before: None, out: String::new(), level, cases: 0, rewrites, kept: Kept::default() }
    }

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
        let read = (self.level <= MOST_LEVELS).then(|| self.commands(Ends::Bracket)).flatten();
        self.level -= 1;
        read
    }

    /// Writes the backtick substitution that opens here as `$(...)` and gives its commands.
    fn copy_backticks(&mut self, quoted: bool) -> Option<String> {
        let (body, end) = backtick_body(self.rest, quoted)?;
        let mut inner = Reader::new(&body, self.level + 1, self.rewrites);
        (inner.level <= MOST_LEVELS).then(|| inner.commands(Ends::Text)).flatten()?;
        self.out.push_str(&format!("$({})", inner.out));
        self.before = Some(')');
        self.rest = &self.rest[end..];
        Some(inner.out)
    }

    /// Passes the comment that starts here: its text runs nothing, and its line goes on into none. Inside brackets or
    /// backticks one that holds a quote or a bracket may end them.
    fn skip_comment(&mut self) -> Option<()> {
        let (comment, rest) = self.rest.split_at(self.rest.find('\n').unwrap_or(self.rest.len()));
        let plain = self.level == self.cases || !comment.contains(['"', '\'', '`', '(', ')']);
        (self.rewrites && plain).then(|| self.rest = rest)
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

    /// Reads commands: to the end of the text, past the `)` that closes them, or past the end of an arm but not past an
    /// `esac`.
    fn commands(&mut self, ends: Ends) -> Option<()> {
        let source = self.rest.len();
        let mut held = Vec::new();
        loop {
            let Some(next) = self.rest.chars().next() else {
                self.write_held(&mut held);
                return (ends == Ends::Text).then_some(());
            };
            let after_word = self.rest.strip_prefix("case").map(|rest| rest.chars().next().is_none_or(char::is_whitespace));
            if starts_word(self.before) && after_word == Some(true) {
                if !self.rewrites {
                    return None;
                }
                if self.opens_case() {
                    self.case()?;
                    continue;
                }
            }
            if ends == Ends::Arm && starts_word(self.before) && self.closes_case()? {
                return Some(());
            }
            if starts_word(self.before) && next == '#' {
                self.skip_comment()?;
                continue;
            }
            if self.ends_command(next) {
                self.write_held(&mut held);
            }
            if next == '\n' && self.level == 0 {
                self.kept = Kept { written: self.out.len(), read: source - self.rest.len() };
            }
            if ends == Ends::Arm && self.pass_arm_end() {
                return Some(());
            }
            if next == ')' {
                return (ends == Ends::Bracket).then(|| self.copy(1));
            }
            self.piece(next, &mut held)?;
        }
    }

    /// Reads what starts with `next`: one character, or a quoted text, group or substitution whole.
    fn piece(&mut self, next: char, held: &mut Vec<String>) -> Option<()> {
        match next {
            '\\' => self.copy_escaped()?,
            '`' => held.push(self.copy_backticks(false)?),
            '\'' | '"' if self.before == Some('$') => {
                if !self.rewrites {
                    return None;
                }
                if next == '\'' {
                    return self.copy_ansi();
                }
                // A text to be translated: it is read as one without the `$`.
                self.out.pop();
                self.double_quoted(held)?;
            }
            '\'' => {
                let end = self.rest[1..].find('\'')?;
                self.copy(end + 2);
            }
            '"' => self.double_quoted(held)?,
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
            _ => self.copy_char()?,
        }
        Some(())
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
                '`' => {
                    self.out.push('"');
                    held.push(self.copy_backticks(true)?);
                    self.out.push('"');
                }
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
    let mut reader = Reader::new(line, 0, false);
    reader.commands(Ends::Text)?;
    Some(reader.out)
}

/// The lines of `text` to judge in place of those read for certain, its comments left out, and how many bytes of it they
/// stand for: all, or those above the first line that cannot be read.
pub fn unnested_lines(text: &str) -> (String, usize) {
    let mut reader = Reader::new(text, 0, true);
    if reader.commands(Ends::Text).is_some() {
        return (reader.out, text.len());
    }
    reader.out.truncate(reader.kept.written);
    (reader.out, reader.kept.read)
}

#[cfg(test)]
mod tests {
    use super::{unnested, unnested_lines};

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
            (r#"echo "a `b "c"` d""#, "echo \"a \"$(b \"c\")\" d\" ; (b \"c\"\n)"),
            (r"echo `a \`b \$c\``", "echo $(a $(b $c) ; (b $c\n)) ; (a $(b $c) ; (b $c\n)\n)"),
            (r#"echo "`a \"b\"`""#, "echo \"\"$(a \"b\")\"\" ; (a \"b\"\n)"),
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
            r#"echo "$(b `c "d")""#,
            r#"echo `b "c`"#,
            r#"echo "$(b $'\'' "c")""#,
            r#"echo "${x:-"$(b)"}""#,
            r#"echo "a") "$(b "c")""#,
            &deep,
        ] {
            assert_eq!(unnested(line), None, "{line}");
        }
    }

    #[test]
    fn lines_are_read_up_to_the_first_that_cannot_be() {
        for (text, lines, read) in [
            ("a # it's \\\nb", "a \nb", "a # it's \\\nb"),
            ("a\nb \"$(c \"d\")\"\ne '", "a\nb \"\"$(c \"d\")\"\" ; (c \"d\"\n)", "a\nb \"$(c \"d\")\""),
            ("a \"$(b # it's \")\"\n\")\"", "", ""),
            ("a \"$(b # c\nd)\"", "a \"\"$(b \nd)\"\" ; (b \nd\n)", "a \"$(b # c\nd)\""),
            (r"a $'it\'s\n' $'b' && c", "a 'it'\"'\"'s\n' 'b' && c", r"a $'it\'s\n' $'b' && c"),
            (r#"a $"b $(c "d")" e"#, "a \"b \"$(c \"d\")\"\" e ; (c \"d\"\n)", r#"a $"b $(c "d")" e"#),
            (r"a '$' b\$'c'", r"a '$' b\$'c'", r"a '$' b\$'c'"),
            (
                "if a; then case $x in (b|'c)') d \"$(e)\" ;; *) cd f && g;& h) esac; i | wc",
                "if a; then { : $x ; d \"\"$(e)\"\"  ; (e\n) ; cd f && g ;  ; }; i | wc",
                "if a; then case $x in (b|'c)') d \"$(e)\" ;; *) cd f && g;& h) esac; i | wc",
            ),
            ("a \"$(case b in c) d \"e\";; esac)\"", "a \"\"$({ : b ; d \"e\" ; })\"\" ; ({ : b ; d \"e\" ; }\n)", "a \"$(case b in c) d \"e\";; esac)\""),
            ("a\ncase b in\n  c) d # e\n  ;;\nesac\nf", "a\n{ : b ; d \n   ; }\nf", "a\ncase b in\n  c) d # e\n  ;;\nesac\nf"),
            ("a\ncase b in c) d;;\ne", "a", "a"),
            ("case b in c) echo esac;; d) e;; esac", "{ : b ; echo esac ; e ; }", "case b in c) echo esac;; d) e;; esac"),
            ("echo case b $'\\''", "echo case b ''\"'\"''", "echo case b $'\\''"),
            ("case b in c) echo $(d) esac;; e) f;; esac", "", ""),
            ("case b in $(c)) d;; esac", "", ""),
            (r"a $'b\'", "", ""),
        ] {
            assert_eq!(unnested_lines(text), (lines.to_string(), read.len()), "{text}");
        }
    }
}
