//! A bash line whose double-quoted texts hold substitutions with quotes of their own, written for judging: no quote
//! stands inside another, and the commands of every substitution follow the command that holds it. `echo "a $(b "c")"`
//! becomes `echo "a "$(b "c")"" ; (b "c"` and a line with `)`, so each command is a segment, in the loop and folder it runs in. The line is
//! never run. A backtick substitution is written as the `$(...)` it equals. It fails closed: a construct that could end a
//! quote or a substitution elsewhere (a heredoc, a quote in `${}`), one left open and nesting past [`MOST_LEVELS`] give no
//! line. Comments, `case` statements and `$'` strings are such constructs for [`unnested`]; [`unnested_lines`] reads them.

mod ansi;
mod position;
mod rewritten;

use position::{lead, Place};

/// Each level repeats what it holds.
const MOST_LEVELS: usize = 5;

/// A form that runs commands which cannot be told for certain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// A `$'...'` string that may spell any word.
    Spelling,
    /// A `case` statement or a `coproc`.
    Form,
}

impl Doubt {
    /// What a refusal says of it.
    pub fn message(self) -> &'static str {
        match self {
            Doubt::Spelling => "A $'...' string in it holds an escape that cannot be read for certain: write the character itself.",
            Doubt::Form => "It holds a case statement or a coproc that cannot be read for certain: use if and plain patterns, or put the code in a scratchpad file.",
        }
    }
}

/// The lines of a text read for certain.
#[derive(Debug, PartialEq, Eq)]
pub struct Lines {
    /// What to judge in their place.
    pub text: String,
    /// How many bytes of the text they stand for.
    pub read: usize,
    /// What stopped the reading, where it is such a form.
    pub doubt: Option<Doubt>,
    /// Whether a `case` statement or a `$'` string is written anew in them.
    pub rewritten: bool,
}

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
    place: Place,
    doubt: Option<Doubt>,
    rewritten: bool,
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
        Reader {
            rest: text,
            before: None,
            out: String::new(),
            level,
            cases: 0,
            rewrites,
            place: Place::default(),
            doubt: None,
            rewritten: false,
            kept: Kept::default(),
        }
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
        let around = std::mem::take(&mut self.place);
        self.nested()?;
        self.place = around;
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
        let read = (inner.level <= MOST_LEVELS).then(|| inner.commands(Ends::Text)).flatten();
        (self.doubt, self.rewritten) = (inner.doubt, self.rewritten || inner.rewritten);
        read?;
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
            if self.rewrites && self.rest.starts_with("\\\n") {
                // The line goes on: nothing stands between what is before it and what follows.
                let before = self.before;
                self.copy(2);
                self.before = before;
                continue;
            }
            let after_case = self.rest.strip_prefix("case").map(|rest| rest.chars().next().is_none_or(char::is_whitespace));
            if !self.rewrites && starts_word(self.before) && after_case == Some(true) {
                return None;
            }
            if starts_word(self.before) && next == '#' {
                self.skip_comment()?;
                continue;
            }
            if self.is_word_start(next) {
                if self.rewrites && self.place == Place::Command {
                    match lead(self.rest) {
                        "case" => {
                            self.case()?;
                            continue;
                        }
                        "esac" if ends == Ends::Arm => return Some(()),
                        "esac" | "coproc" => return self.unsure(Doubt::Form),
                        _ => {}
                    }
                }
                self.enter_word();
            }
            if self.ends_command(next) {
                self.write_held(&mut held);
                self.pass_operator();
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
            '(' => self.copy_group()?,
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

/// The lines of `text` read for certain, its comments left out: all, or those above the first line that cannot be read.
pub fn unnested_lines(text: &str) -> Lines {
    let mut reader = Reader::new(text, 0, true);
    let mut read = text.len();
    if reader.commands(Ends::Text).is_none() {
        reader.out.truncate(reader.kept.written);
        read = reader.kept.read;
    }
    Lines { text: reader.out, read, doubt: reader.doubt, rewritten: reader.rewritten }
}

#[cfg(test)]
mod tests {
    use super::{unnested, unnested_lines, Doubt};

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
            ("case b in c) echo $(d) esac;; e) f;; esac", "{ : b ; echo $(d) esac ; (d\n) ; f ; }", "case b in c) echo $(d) esac;; e) f;; esac"),
            ("case b in $(c)) d;; esac", "", ""),
            (r"a $'b\'", "", ""),
        ] {
            let found = unnested_lines(text);
            assert_eq!((found.text.as_str(), found.read), (lines, read.len()), "{text}");
        }
    }

    #[test]
    fn a_case_statement_is_read_wherever_a_command_starts_and_nowhere_else() {
        for (text, lines) in [
            ("case b in c) (d) esac; e", "{ : b ; (d)  ; }; e"),
            ("case b in c) { d; } esac; e", "{ : b ; { d; }  ; }; e"),
            ("case b in c) if d; then e; fi esac; f", "{ : b ; if d; then e; fi  ; }; f"),
            ("case b in c) for d in e; do f; done esac; g", "{ : b ; for d in e; do f; done  ; }; g"),
            ("case b in c) case d in e) f;; esac esac; g", "{ : b ; { : d ; f ; }  ; }; g"),
            ("if case b in c) d;; esac; then e; fi", "if { : b ; d ; }; then e; fi"),
            ("while ! case b in c) d;; esac; do e; done", "while ! { : b ; d ; }; do e; done"),
            ("until time -p case b in c) d;; esac; do e; done", "until time -p { : b ; d ; }; do e; done"),
            ("f() case b in c) d;; esac; e", "f() { : b ; d ; }; e"),
            ("function f { case b in c) d;; esac; }", "function f { { : b ; d ; }; }"),
            ("a &&\\\ncase b in c) d;; esac", "a &&\\\n{ : b ; d ; }"),
            ("for case in esac; do if b; then c; fi; done", "for case in esac; do if b; then c; fi; done"),
            ("echo then case b; a=(case b); [[ a && case == b ]]", "echo then case b; a=(case b); [[ a && case == b ]]"),
        ] {
            assert_eq!(unnested_lines(text).text, lines, "{text}");
        }
    }

    #[test]
    fn a_form_that_may_run_anything_is_named_and_a_torn_line_is_not() {
        for (text, doubt) in [
            (r"a $'\x{72}'", Some(Doubt::Spelling)),
            (r"a `b $'\x{72}'`", Some(Doubt::Spelling)),
            ("case b in $(c)) d;; esac", Some(Doubt::Form)),
            ("case b in @(c|d)) e;; esac", Some(Doubt::Form)),
            ("for case in esac; do case; done", Some(Doubt::Form)),
            ("coproc a { b; }", Some(Doubt::Form)),
            ("a; esac", Some(Doubt::Form)),
            ("case b in c) d", None),
            ("case b", None),
            (r"a $'b", None),
            ("a \"$(cat <<'E'\nb\nE\n)\"", None),
            ("echo coproc esac", None),
        ] {
            assert_eq!(unnested_lines(text).doubt, doubt, "{text}");
        }
    }
}
