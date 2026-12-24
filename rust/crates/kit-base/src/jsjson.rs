//! `JSON.parse` for text the harness sends. It takes what `serde_json` refuses and JavaScript takes: unpaired
//! surrogate escapes (read as U+FFFD, a Rust string holding no surrogate), numbers beyond `f64` (read as `null`, which
//! is what `JSON.stringify` writes for them) and nesting past 128. An integral number is held as an integer. Nesting
//! past [`MAX_DEPTH`] is an error: every later walk of a `Value` recurses.

use serde_json::{Map, Value};

pub const MAX_DEPTH: usize = 1000;
const SAFE_INTEGER: f64 = 9_007_199_254_740_992.0;

enum Open {
    Array(Vec<Value>),
    Object(Map<String, Value>, String),
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.skip_space();
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn fail<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at byte {}", self.at))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.text.get(self.at..self.at + 4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()));
        let Some(unit) = digits.and_then(|d| u32::from_str_radix(d, 16).ok()) else { return self.fail("bad \\u escape") };
        self.at += 4;
        Ok(unit)
    }

    fn escape(&mut self) -> Result<char, String> {
        let Some(kind) = self.peek() else { return self.fail("unfinished string") };
        self.at += 1;
        Ok(match kind {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let unit = self.hex4()?;
                if (0xd800..0xdc00).contains(&unit) && self.text[self.at..].starts_with("\\u") {
                    let back = self.at;
                    self.at += 2;
                    let low = self.hex4()?;
                    if (0xdc00..0xe000).contains(&low) {
                        let point = 0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00);
                        return Ok(char::from_u32(point).unwrap_or('\u{fffd}'));
                    }
                    self.at = back;
                }
                char::from_u32(unit).unwrap_or('\u{fffd}')
            }
            _ => return self.fail("bad escape"),
        })
    }

    /// The text of a string whose opening quote is consumed.
    fn string(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            let rest = &self.text[self.at..];
            let Some(stop) = rest.bytes().position(|b| b == b'"' || b == b'\\' || b < 0x20) else {
                return self.fail("unfinished string");
            };
            out.push_str(&rest[..stop]);
            self.at += stop + 1;
            match rest.as_bytes()[stop] {
                b'"' => return Ok(out),
                b'\\' => out.push(self.escape()?),
                _ => return self.fail("control character in a string"),
            }
        }
    }

    fn digits(&mut self) -> Result<(), String> {
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
        if self.at == start { self.fail("digit expected") } else { Ok(()) }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.at;
        self.at += usize::from(self.peek() == Some(b'-'));
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else {
            self.digits()?;
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            self.digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            self.at += usize::from(matches!(self.peek(), Some(b'+' | b'-')));
            self.digits()?;
        }
        let Ok(x) = self.text[start..self.at].parse::<f64>() else { return self.fail("bad number") };
        Ok(if x.fract() == 0.0 && x.abs() <= SAFE_INTEGER { Value::from(x as i64) } else { Value::from(x) })
    }

    fn scalar(&mut self) -> Result<Value, String> {
        for (word, value) in [("true", Value::Bool(true)), ("false", Value::Bool(false)), ("null", Value::Null)] {
            if self.text[self.at..].starts_with(word) {
                self.at += word.len();
                return Ok(value);
            }
        }
        match self.peek() {
            Some(b'"') => {
                self.at += 1;
                self.string().map(Value::String)
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => self.fail("value expected"),
        }
    }

    fn key(&mut self) -> Result<String, String> {
        if !self.eat(b'"') {
            return self.fail("property name expected");
        }
        let key = self.string()?;
        if !self.eat(b':') {
            return self.fail("':' expected");
        }
        Ok(key)
    }

    fn document(&mut self) -> Result<Value, String> {
        let mut open: Vec<Open> = Vec::new();
        loop {
            self.skip_space();
            let mut value = match self.peek() {
                Some(b'[' | b'{') if open.len() >= MAX_DEPTH => return self.fail("nested too deeply"),
                Some(b'[') => {
                    self.at += 1;
                    if !self.eat(b']') {
                        open.push(Open::Array(Vec::new()));
                        continue;
                    }
                    Value::Array(Vec::new())
                }
                Some(b'{') => {
                    self.at += 1;
                    if !self.eat(b'}') {
                        let key = self.key()?;
                        open.push(Open::Object(Map::new(), key));
                        continue;
                    }
                    Value::Object(Map::new())
                }
                _ => self.scalar()?,
            };
            loop {
                match open.pop() {
                    None => {
                        self.skip_space();
                        return if self.at == self.text.len() { Ok(value) } else { self.fail("text after the value") };
                    }
                    Some(Open::Array(mut items)) => {
                        items.push(value);
                        if self.eat(b',') {
                            open.push(Open::Array(items));
                            break;
                        }
                        if !self.eat(b']') {
                            return self.fail("',' or ']' expected");
                        }
                        value = Value::Array(items);
                    }
                    Some(Open::Object(mut map, key)) => {
                        map.insert(key, value);
                        if self.eat(b',') {
                            let key = self.key()?;
                            open.push(Open::Object(map, key));
                            break;
                        }
                        if !self.eat(b'}') {
                            return self.fail("',' or '}' expected");
                        }
                        value = Value::Object(map);
                    }
                }
            }
        }
    }
}

pub fn parse(text: &str) -> Result<Value, String> {
    Reader { text, at: 0 }.document()
}
