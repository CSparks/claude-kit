//! A second reading of a script, for calls the mask of the JavaScript twin loses: it keeps the code of `${…}` visible and
//! takes a regex literal whole, so a quote or backtick inside one opens no string. It only ever adds refusals: the lint
//! reports what either reading finds (a deliberate difference, tests/differences.json).

/// The deepest template nesting either reading follows; a check that overflows its stack takes the service with it.
pub const MAX_NESTING: usize = 200;

/// Words after which a `/` opens a regex literal rather than divides.
const BEFORE_REGEX: &[&str] = &["await", "case", "delete", "do", "else", "in", "instanceof", "new", "of", "return", "throw", "typeof", "void", "yield"];

/// The script with comments, string, regex and template text replaced by `x`, byte for byte, line ends kept.
/// `None` when templates nest deeper than [`MAX_NESTING`].
pub fn code_mask(script: &str) -> Option<String> {
    let mut lexer = Lexer { src: script.as_bytes(), out: script.as_bytes().to_vec(), deep: false };
    lexer.code(0, 0);
    (!lexer.deep).then(|| String::from_utf8(lexer.out).expect("whole characters are replaced"))
}

struct Lexer<'a> {
    src: &'a [u8],
    out: Vec<u8>,
    deep: bool,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || !byte.is_ascii()
}

impl Lexer<'_> {
    fn fill(&mut self, from: usize, to: usize) {
        for byte in self.out.iter_mut().take(to).skip(from) {
            if *byte != b'\n' {
                *byte = b'x';
            }
        }
    }

    /// The end of the line or block comment that starts at `i`, `None` when none does.
    fn comment_end(&self, i: usize) -> Option<usize> {
        let rest = &self.src[i..];
        if rest.starts_with(b"//") {
            return Some(rest.iter().position(|&byte| byte == b'\n').map_or(self.src.len(), |found| i + found));
        }
        rest.starts_with(b"/*").then(|| rest[2..].windows(2).position(|pair| pair == b"*/").map_or(self.src.len(), |found| i + found + 4))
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

    /// Reads code from `start`; inside an interpolation (`nesting` above 0) gives the position of its closing `}`.
    fn code(&mut self, start: usize, nesting: usize) -> usize {
        let src = self.src;
        let mut braces = 0usize;
        let mut regex_next = true;
        let mut i = start;
        while i < src.len() {
            if let Some(end) = self.comment_end(i) {
                self.fill(i, end);
                i = end;
                continue;
            }
            let byte = src[i];
            match byte {
                b'"' | b'\'' => {
                    let mut end = i + 1;
                    while end < src.len() && src[end] != byte && src[end] != b'\n' {
                        end += if src[end] == b'\\' { 2 } else { 1 };
                    }
                    self.fill(i + 1, end);
                    i = end + 1;
                    regex_next = false;
                }
                b'`' => {
                    i = self.template(i, nesting);
                    regex_next = false;
                }
                b'/' => match self.regex_end(i).filter(|_| regex_next) {
                    Some(end) => {
                        self.fill(i + 1, end);
                        i = end + 1;
                        regex_next = false;
                    }
                    None => {
                        i += 1;
                        regex_next = true;
                    }
                },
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
                _ if byte.is_ascii_whitespace() => i += 1,
                _ if is_word(byte) => {
                    let end = src[i..].iter().position(|&next| !is_word(next)).map_or(src.len(), |found| i + found);
                    let member = i > 0 && src[i - 1] == b'.';
                    regex_next = !member && BEFORE_REGEX.iter().any(|word| word.as_bytes() == &src[i..end]);
                    i = end;
                }
                _ => {
                    regex_next = !matches!(byte, b')' | b']');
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
                self.fill(text_from, i);
                return i + 1;
            } else if src[i..].starts_with(b"${") {
                self.fill(text_from, i);
                if nesting == MAX_NESTING {
                    self.deep = true;
                    return src.len();
                }
                i = self.code(i + 2, nesting + 1) + 1;
                text_from = i;
            } else {
                i += 1;
            }
        }
        self.fill(text_from, src.len());
        src.len()
    }
}
