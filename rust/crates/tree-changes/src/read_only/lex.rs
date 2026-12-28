//! The one line shape that can be proven: words and quoted literals joined by `|`, `&&`, `||` and `;`, with the
//! redirects that discard. Anything else is no line here.

/// A literal stretch of a word, or a variable it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Var { name: String, quoted: bool },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Word {
    pub parts: Vec<Part>,
}

impl Word {
    fn text(&mut self, c: char) {
        match self.parts.last_mut() {
            Some(Part::Text(held)) => held.push(c),
            _ => self.parts.push(Part::Text(c.to_string())),
        }
    }

    /// The word as written, when it names no variable.
    pub fn literal(&self) -> Option<String> {
        self.parts.iter().map(|part| match part {
            Part::Text(text) => Some(text.as_str()),
            Part::Var { .. } => None,
        }).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Pipe,
    And,
    Or,
    Then,
}

#[derive(Debug, Default)]
pub struct Command {
    pub words: Vec<Word>,
    /// What joins it to the command before, None for the first.
    pub before: Option<Join>,
    pub after: Option<Join>,
}

struct Lexer {
    text: Vec<char>,
    at: usize,
    powershell: bool,
    done: Vec<Command>,
    command: Command,
    word: Option<Word>,
    /// The word holds an unquoted glob character.
    glob: bool,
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
        if std::mem::take(&mut self.glob) && !self.powershell {
            let starts = matches!(word.parts.first(), Some(Part::Text(text)) if !text.starts_with(['-', '*', '?', '[']));
            starts.then_some(())?;
        }
        self.command.words.push(word);
        Some(())
    }

    fn join(&mut self, join: Join) -> Option<()> {
        self.end_word()?;
        (!self.command.words.is_empty()).then_some(())?;
        let mut command = std::mem::replace(&mut self.command, Command { before: Some(join), ..Command::default() });
        command.after = Some(join);
        self.done.push(command);
        Some(())
    }

    /// The name after a `$`; None for any other expansion.
    fn variable(&mut self, quoted: bool) -> Option<()> {
        let braced = self.take("{");
        let mut name = String::new();
        while let Some(c) = self.peek().filter(|c| c.is_ascii_alphabetic() || *c == '_' || (!name.is_empty() && c.is_ascii_digit())) {
            name.push(c);
            self.at += 1;
        }
        (!name.is_empty() && (!braced || self.take("}"))).then_some(())?;
        self.word().parts.push(Part::Var { name, quoted });
        Some(())
    }

    fn single_quoted(&mut self) -> Option<()> {
        self.word().text_empty();
        loop {
            match self.next()? {
                '\'' if self.powershell && self.take("'") => self.word().text('\''),
                '\'' => return Some(()),
                c => self.word().text(c),
            }
        }
    }

    fn double_quoted(&mut self) -> Option<()> {
        self.word().text_empty();
        loop {
            match self.next()? {
                '"' if self.powershell && self.take("\"") => self.word().text('"'),
                '"' => return Some(()),
                '`' => return None,
                '$' if self.powershell => return None,
                '$' => match self.peek() {
                    Some('{') => self.variable(true)?,
                    Some(c) if c.is_ascii_alphabetic() || c == '_' => self.variable(true)?,
                    Some(c) if c.is_ascii_digit() || "(?!#@*-$".contains(c) => return None,
                    _ => self.word().text('$'),
                },
                '\\' if !self.powershell => match self.next()? {
                    c @ ('"' | '\\' | '$' | '`') => self.word().text(c),
                    '\n' => return None,
                    c => {
                        self.word().text('\\');
                        self.word().text(c);
                    }
                },
                c => self.word().text(c),
            }
        }
    }

    /// `>/dev/null`, `2>/dev/null`, `2>&1` and PowerShell's `2>$null`, past the `>`.
    fn redirect(&mut self) -> Option<()> {
        let stream = match self.word.as_ref().and_then(Word::literal) {
            Some(word) if word.chars().all(|c| c.is_ascii_digit()) => {
                self.word = None;
                Some(word)
            }
            _ => None,
        };
        self.end_word()?;
        while self.take(" ") {}
        let to_error = stream.as_deref() == Some("2");
        (stream.is_none() || to_error).then_some(())?;
        let discards = (to_error && self.take("&1")) || if self.powershell { to_error && self.take("$null") } else { self.take("/dev/null") };
        let ends = self.peek().is_none_or(|c| " \t;|&".contains(c));
        (discards && ends).then_some(())
    }

    fn step(&mut self, c: char) -> Option<()> {
        match c {
            ' ' | '\t' => self.end_word(),
            ';' => self.join(Join::Then),
            '|' if self.take("|") => self.join(Join::Or),
            '|' if self.peek() != Some('&') => self.join(Join::Pipe),
            '&' if self.take("&") => self.join(Join::And),
            '>' => self.redirect(),
            '\'' => self.single_quoted(),
            '"' => self.double_quoted(),
            '$' if !self.powershell => self.variable(false),
            '#' if self.word.is_none() => None,
            '$' | '(' | ')' | '{' | '}' | '<' | '&' | '|' | '`' | '\n' | '\r' => None,
            '@' if self.powershell => None,
            ':' if self.powershell && self.peek() == Some(':') => None,
            '#' if self.powershell => None,
            '\\' if !self.powershell => None,
            c if c.is_control() => None,
            c => {
                self.glob |= matches!(c, '*' | '?' | '[');
                self.word().text(c);
                Some(())
            }
        }
    }
}

impl Word {
    /// An opening quote makes a word even when nothing stands in it.
    fn text_empty(&mut self) {
        if !matches!(self.parts.last(), Some(Part::Text(_))) {
            self.parts.push(Part::Text(String::new()));
        }
    }
}

/// The commands of `line`, None when it has any other shape.
pub fn lex(line: &str, powershell: bool) -> Option<Vec<Command>> {
    // PowerShell reads typographic quotes and dashes as the plain ones.
    (!powershell || line.is_ascii()).then_some(())?;
    let text = line.trim().chars().collect();
    let mut lexer = Lexer { text, at: 0, powershell, done: Vec::new(), command: Command::default(), word: None, glob: false };
    while let Some(c) = lexer.next() {
        lexer.step(c)?;
    }
    lexer.end_word()?;
    if lexer.command.words.is_empty() {
        // A closing `;` ends the line; a pipe or `&&` with nothing after it does not.
        (lexer.command.before == Some(Join::Then)).then_some(())?;
    } else {
        lexer.done.push(lexer.command);
    }
    (!lexer.done.is_empty()).then_some(lexer.done)
}
