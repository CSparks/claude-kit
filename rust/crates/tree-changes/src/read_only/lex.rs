//! The one Bash line shape that can be proven: words and quoted literals joined by `|`, `&&`, `||` and `;`, with the
//! redirects that discard. Anything else is no line here.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Word {
    /// The word as the program gets it.
    pub text: String,
    /// It holds an unquoted glob character.
    pub glob: bool,
    quoted: bool,
}

struct Lexer {
    text: Vec<char>,
    at: usize,
    done: Vec<Vec<Word>>,
    command: Vec<Word>,
    word: Option<Word>,
    /// The last join was `;`, which may end a line.
    ended: bool,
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
        if word.glob {
            (!word.text.starts_with(['-', '*', '?', '['])).then_some(())?;
        }
        self.command.push(word);
        Some(())
    }

    fn join(&mut self, then: bool) -> Option<()> {
        self.end_word()?;
        (!self.command.is_empty()).then_some(())?;
        self.done.push(std::mem::take(&mut self.command));
        self.ended = then;
        Some(())
    }

    fn quoted(&mut self, quote: char) -> Option<()> {
        self.word().quoted = true;
        loop {
            match self.next()? {
                c if c == quote => return Some(()),
                '\\' if quote == '"' => {
                    let escaped = self.next()?;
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
        let ends = self.peek().is_none_or(|c| " \t;|&".contains(c));
        (discards && ends).then_some(())
    }

    fn step(&mut self, c: char) -> Option<()> {
        match c {
            ' ' | '\t' => self.end_word(),
            ';' => self.join(true),
            '|' if self.take("|") => self.join(false),
            '|' if self.peek() != Some('&') => self.join(false),
            '&' if self.take("&") => self.join(false),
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
pub fn lex(line: &str) -> Option<Vec<Vec<Word>>> {
    let text = line.trim().chars().collect();
    let mut lexer = Lexer { text, at: 0, done: Vec::new(), command: Vec::new(), word: None, ended: false };
    while let Some(c) = lexer.next() {
        lexer.step(c)?;
    }
    lexer.end_word()?;
    if lexer.command.is_empty() {
        lexer.ended.then_some(())?;
    } else {
        lexer.done.push(lexer.command);
    }
    (!lexer.done.is_empty()).then_some(lexer.done)
}
