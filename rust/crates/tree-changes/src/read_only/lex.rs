//! The one Bash line shape that can be proven: words and quoted literals joined by `|`, `&&`, `||`, `;` and newlines,
//! with the redirects that discard. Anything else is no line here; a newline stands only between two commands.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Word {
    /// The word as the program gets it.
    pub text: String,
    /// It holds an unquoted glob character.
    pub glob: bool,
    quoted: bool,
}

impl Word {
    /// Unquoted `--include=*.<ext>` or `--exclude=*.<ext>`, a glob that names no file of its own.
    pub fn is_extension_option(&self) -> bool {
        let extension = self.text.strip_prefix("--include=*.").or_else(|| self.text.strip_prefix("--exclude=*."));
        !self.quoted && extension.is_some_and(|ext| !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric()))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Command {
    pub words: Vec<Word>,
    /// It is joined only by `;`, a newline or `&&`, so it runs in the line's own shell.
    pub sequenced: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Join {
    Then,
    And,
    Other,
}

struct Lexer {
    text: Vec<char>,
    at: usize,
    done: Vec<Command>,
    command: Vec<Word>,
    word: Option<Word>,
    /// What joined the command being read to the one before.
    before: Option<Join>,
}

impl Lexer {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        self.at += usize::from(c.is_some());
        c
    }

    fn take(&mut self, wanted: &str) -> bool {
        let found = wanted.chars().enumerate().all(|(i, c)| self.text.get(self.at + i) == Some(&c));
        self.at += if found { wanted.chars().count() } else { 0 };
        found
    }

    fn word(&mut self) -> &mut Word {
        self.word.get_or_insert_with(Word::default)
    }

    /// A glob that starts a word, or follows `-`, could expand to an option.
    fn end_word(&mut self) -> Option<()> {
        let Some(word) = self.word.take() else { return Some(()) };
        if word.glob && !word.is_extension_option() {
            (!word.text.starts_with(['-', '*', '?', '['])).then_some(())?;
        }
        self.command.push(word);
        Some(())
    }

    fn close(&mut self, after: Option<Join>) {
        let sequenced = [self.before, after].iter().all(|join| *join != Some(Join::Other));
        self.done.push(Command { words: std::mem::take(&mut self.command), sequenced });
        self.before = after;
    }

    fn join(&mut self, join: Join) -> Option<()> {
        self.end_word()?;
        (!self.command.is_empty()).then_some(())?;
        self.close(Some(join));
        Some(())
    }

    /// A newline is a `;`. One after `|`, `&&` or `||` would continue the line.
    fn newline(&mut self) -> Option<()> {
        self.end_word()?;
        if self.command.is_empty() {
            return (self.before == Some(Join::Then)).then_some(());
        }
        self.join(Join::Then)
    }

    fn quoted(&mut self, quote: char) -> Option<()> {
        self.word().quoted = true;
        loop {
            match self.next()? {
                c if c == quote => return Some(()),
                '\n' | '\r' => return None,
                '\\' if quote == '"' => {
                    // Bash drops an escaped newline whole.
                    let escaped = self.next().filter(|c| !matches!(c, '\n' | '\r'))?;
                    if !matches!(escaped, '"' | '\\') {
                        self.word().text.push('\\');
                    }
                    self.word().text.push(escaped);
                }
                c => self.word().text.push(c),
            }
        }
    }

    /// Exactly `2>&1`, `>/dev/null` or `2>/dev/null`, read from its `>`.
    fn redirect(&mut self) -> Option<()> {
        let to_error = match self.word.take() {
            None => false,
            Some(word) => {
                (word.text == "2" && !word.quoted).then_some(())?;
                true
            }
        };
        let discards = (to_error && self.take("&1")) || self.take("/dev/null");
        let ends = self.peek().is_none_or(|c| " \t\n;|&".contains(c));
        (discards && ends).then_some(())
    }

    fn step(&mut self, c: char) -> Option<()> {
        match c {
            ' ' | '\t' => self.end_word(),
            ';' => self.join(Join::Then),
            '\n' => self.newline(),
            '|' if self.take("|") => self.join(Join::Other),
            '|' if self.peek() != Some('&') => self.join(Join::Other),
            '&' if self.take("&") => self.join(Join::And),
            '>' => self.redirect(),
            '\'' | '"' => self.quoted(c),
            '#' if self.word.is_none() => None,
            '(' | ')' | '{' | '}' | '<' | '&' | '|' | '\\' => None,
            c if c.is_control() => None,
            c => {
                let word = self.word();
                word.glob |= matches!(c, '*' | '?' | '[');
                word.text.push(c);
                Some(())
            }
        }
    }
}

/// The commands of `line`, None when it has any other shape.
pub fn lex(line: &str) -> Option<Vec<Command>> {
    let text = line.trim().chars().collect();
    let mut lexer = Lexer { text, at: 0, done: Vec::new(), command: Vec::new(), word: None, before: None };
    while let Some(c) = lexer.next() {
        lexer.step(c)?;
    }
    lexer.end_word()?;
    if lexer.command.is_empty() {
        // Only a `;` may stand at the end.
        (lexer.before == Some(Join::Then)).then_some(())?;
    } else {
        lexer.close(None);
    }
    (!lexer.done.is_empty()).then_some(lexer.done)
}
