//! A second reading of a script, for calls the mask of the JavaScript twin loses: comments become spaces, the code of `${…}`
//! stays visible and a regex literal is taken whole, so a quote or backtick inside one opens no string. It only ever adds
//! refusals: the lint reports what either reading finds (a deliberate difference, tests/differences.json).

/// The deepest template nesting either reading follows; a check that overflows its stack takes the service with it.
pub const MAX_NESTING: usize = 200;

/// Words after which a `/` opens a regex literal rather than divides.
const BEFORE_REGEX: &[&str] = &["await", "case", "delete", "do", "else", "in", "instanceof", "new", "of", "return", "throw", "typeof", "void", "yield"];
/// Words whose `)` is followed by a statement, which may open with a regex literal.
const HEADS: &[&str] = &["for", "if", "while", "with"];

pub struct Reading {
    /// The script with comments as spaces and string, regex and template text as `x`, byte for byte, line ends kept.
    pub code: String,
    /// Where the first string, template or block comment that never closes opens.
    pub unclosed: Option<usize>,
    /// True when templates nest deeper than [`MAX_NESTING`], which ends the reading there.
    pub too_deep: bool,
}

pub fn read(script: &str) -> Reading {
    let mut lexer = Lexer { src: script.as_bytes(), out: script.as_bytes().to_vec(), unclosed: None, too_deep: false };
    lexer.code(0, 0);
    // Whole characters are replaced; the script itself keeps the byte positions should that ever fail.
    let code = String::from_utf8(lexer.out).unwrap_or_else(|_| script.to_string());
    Reading { code, unclosed: lexer.unclosed, too_deep: lexer.too_deep }
}

struct Lexer<'a> {
    src: &'a [u8],
    out: Vec<u8>,
    unclosed: Option<usize>,
    too_deep: bool,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || !byte.is_ascii()
}

fn is_one_of(words: &[&str], word: &[u8]) -> bool {
    words.iter().any(|known| known.as_bytes() == word)
}

impl Lexer<'_> {
    fn fill(&mut self, from: usize, to: usize, with: u8) {
        for byte in self.out.iter_mut().take(to).skip(from) {
            if *byte != b'\n' {
                *byte = with;
            }
        }
    }

    fn never_closed(&mut self, opened: usize) {
        self.unclosed = Some(self.unclosed.map_or(opened, |first| first.min(opened)));
    }

    /// The end of the line or block comment that starts at `i`, `None` when none does.
    fn comment_end(&mut self, i: usize) -> Option<usize> {
        let rest = &self.src[i..];
        if rest.starts_with(b"//") {
            return Some(rest.iter().position(|&byte| byte == b'\n').map_or(self.src.len(), |found| i + found));
        }
        if !rest.starts_with(b"/*") {
            return None;
        }
        let closed = rest[2..].windows(2).position(|pair| pair == b"*/");
        if closed.is_none() {
            self.never_closed(i);
        }
        Some(closed.map_or(self.src.len(), |found| i + found + 4))
    }

    /// The closing `/` of a regex literal opened at `start`; it ends on its own line.
    fn regex_end(&self, start: usize) -> Option<usize> {
        let mut in_class = false;
        let mut i = start + 1;
        while i < self.src.len() && self.src[i] != b'\n' {
            match self.src[i] {
                b'\\' => i += 1,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => return Some(i),
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Masks the string opened at `start` and gives the position after it.
    fn string(&mut self, start: usize) -> usize {
        let src = self.src;
        let quote = src[start];
        let mut end = start + 1;
        while end < src.len() && src[end] != quote && src[end] != b'\n' {
            end += match src[end] {
                b'\\' if src[end + 1..].starts_with(b"\r\n") => 3,
                b'\\' => 2,
                _ => 1,
            };
        }
        if src.get(end) != Some(&quote) {
            self.never_closed(start);
        }
        self.fill(start + 1, end, b'x');
        end + 1
    }

    /// Reads code from `start`; inside an interpolation (`nesting` above 0) gives the position of its closing `}`.
    fn code(&mut self, start: usize, nesting: usize) -> usize {
        let src = self.src;
        let mut braces = 0usize;
        // For each open `(`, whether it belongs to a statement head.
        let mut parens: Vec<bool> = Vec::new();
        let mut head_next = false;
        let mut regex_next = true;
        let mut i = start;
        while i < src.len() {
            if let Some(end) = self.comment_end(i) {
                self.fill(i, end, b' ');
                i = end;
                continue;
            }
            let byte = src[i];
            if byte.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            let after_head = std::mem::take(&mut head_next);
            match byte {
                b'"' | b'\'' => {
                    i = self.string(i);
                    regex_next = false;
                }
                b'`' => {
                    i = self.template(i, nesting);
                    regex_next = false;
                }
                b'/' => match self.regex_end(i).filter(|_| regex_next) {
                    Some(end) => {
                        self.fill(i + 1, end, b'x');
                        i = end + 1;
                        regex_next = false;
                    }
                    None => {
                        i += 1;
                        regex_next = true;
                    }
                },
                b'(' => {
                    parens.push(after_head);
                    i += 1;
                    regex_next = true;
                }
                b')' => {
                    regex_next = parens.pop().unwrap_or(false);
                    i += 1;
                }
                b'{' => {
                    braces += 1;
                    i += 1;
                    regex_next = true;
                }
                b'}' => {
                    if nesting > 0 && braces == 0 {
                        return i;
                    }
                    braces = braces.saturating_sub(1);
                    i += 1;
                    regex_next = true;
                }
                // `++` and `--` leave what may follow as it was.
                b'+' | b'-' if src.get(i + 1) == Some(&byte) => i += 2,
                _ if is_word(byte) => {
                    let end = src[i..].iter().position(|&next| !is_word(next)).map_or(src.len(), |found| i + found);
                    let word = &src[i..end];
                    let member = i > 0 && src[i - 1] == b'.';
                    // `for await (`
                    head_next = !member && (is_one_of(HEADS, word) || (after_head && word == b"await"));
                    regex_next = !member && is_one_of(BEFORE_REGEX, word);
                    i = end;
                }
                _ => {
                    regex_next = byte != b']';
                    i += 1;
                }
            }
        }
        src.len()
    }

    /// Reads the template opened at `start`, masking its text only; gives the position after it.
    fn template(&mut self, start: usize, nesting: usize) -> usize {
        let src = self.src;
        let mut text_from = start + 1;
        let mut i = text_from;
        while i < src.len() {
            if src[i] == b'\\' {
                i += 2;
            } else if src[i] == b'`' {
                self.fill(text_from, i, b'x');
                return i + 1;
            } else if src[i..].starts_with(b"${") {
                self.fill(text_from, i, b'x');
                if nesting == MAX_NESTING {
                    self.too_deep = true;
                    return src.len();
                }
                i = self.code(i + 2, nesting + 1) + 1;
                text_from = i;
            } else {
                i += 1;
            }
        }
        // Past the nesting cap the reading stopped early, so nothing is known about where this one closes.
        if !self.too_deep {
            self.never_closed(start);
        }
        self.fill(text_from, src.len(), b'x');
        src.len()
    }
}
