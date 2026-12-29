//! What follows a backslash.

use super::{named_set, Reader, Refused, NOTHING, WORD};

/// The character an escape stands for, or none: half a surrogate pair is no character of a Rust text.
pub(super) enum Escaped {
    Char(char),
    Half,
}

const MAX_OCTAL: u32 = 0o377;

impl Reader {
    /// Reads the escape after a backslash. True when it was `\b` or `\B`, which take no quantifier.
    pub(super) fn escape(&mut self) -> Result<bool, Refused> {
        let Some(c) = self.peek() else { return Err(Refused::Invalid) };
        if matches!(c, 'b' | 'B') {
            self.at += 1;
            self.word_edge(c == 'b');
            return Ok(true);
        }
        if let Some(set) = named_set(c) {
            self.at += 1;
            self.out.push_str(&set);
            return Ok(false);
        }
        if c == 'k' && self.groups.iter().any(Option::is_some) {
            self.at += 1;
            return self.named_reference().map(|()| false);
        }
        if ('1'..='9').contains(&c) {
            let digits: String = self.chars[self.at..].iter().take_while(|c| c.is_ascii_digit()).collect();
            if let Some(group) = digits.parse::<usize>().ok().filter(|group| *group <= self.groups.len()) {
                self.at += digits.len();
                self.reference(group);
                return Ok(false);
            }
        }
        match self.character()? {
            Escaped::Char(c) => self.literal(c),
            Escaped::Half => self.out.push_str(NOTHING),
        }
        Ok(false)
    }

    fn word_edge(&mut self, at_edge: bool) {
        match (at_edge, self.looks) {
            (true, false) => self.out.push_str(r"(?-u:\b)"),
            // The plain engine has no `\B` over text.
            (false, false) => self.looks = true,
            (true, true) => self.out.push_str(&format!("(?:(?<={WORD})(?!{WORD})|(?<!{WORD})(?={WORD}))")),
            (false, true) => self.out.push_str(&format!("(?:(?<={WORD})(?={WORD})|(?<!{WORD})(?!{WORD}))")),
        }
    }

    fn reference(&mut self, group: usize) {
        self.looks = true;
        self.out.push_str(&format!(r"(?:\{group})"));
    }

    fn named_reference(&mut self) -> Result<(), Refused> {
        if !self.take("<") {
            return Err(Refused::Invalid);
        }
        let name: String = self.chars[self.at..].iter().take_while(|c| **c != '>').collect();
        self.at += name.chars().count();
        let group = self.groups.iter().position(|group| group.as_deref() == Some(&name)).ok_or(Refused::Invalid)?;
        if !self.take(">") {
            return Err(Refused::Invalid);
        }
        self.reference(group + 1);
        Ok(())
    }

    fn hex(&self, from: usize, digits: usize) -> Option<u32> {
        let text: String = self.chars.get(from..from + digits)?.iter().collect();
        text.bytes().all(|b| b.is_ascii_hexdigit()).then(|| u32::from_str_radix(&text, 16).ok()).flatten()
    }

    /// The character of an escape that names one, inside a class or outside.
    pub(super) fn character(&mut self) -> Result<Escaped, Refused> {
        let Some(c) = self.peek() else { return Err(Refused::Invalid) };
        self.at += 1;
        let named = match c {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            'f' => '\u{c}',
            'c' => return Ok(Escaped::Char(self.control())),
            'x' => match self.hex(self.at, 2).and_then(char::from_u32) {
                Some(found) => {
                    self.at += 2;
                    found
                }
                None => c,
            },
            'u' => return Ok(self.unit()),
            '0'..='7' => self.octal(c),
            _ => c,
        };
        Ok(Escaped::Char(named))
    }

    /// `\cJ`; without a letter the backslash stands for itself and the `c` is read next.
    fn control(&mut self) -> char {
        match self.peek().filter(char::is_ascii_alphabetic) {
            Some(letter) => {
                self.at += 1;
                char::from(letter as u8 % 32)
            }
            None => {
                self.at -= 1;
                '\\'
            }
        }
    }

    fn unit(&mut self) -> Escaped {
        const HIGH: std::ops::Range<u32> = 0xD800..0xDC00;
        const LOW: std::ops::Range<u32> = 0xDC00..0xE000;
        let Some(first) = self.hex(self.at, 4) else { return Escaped::Char('u') };
        self.at += 4;
        if HIGH.contains(&first) && self.chars.get(self.at..self.at + 2) == Some(&['\\', 'u']) {
            if let Some(second) = self.hex(self.at + 2, 4).filter(|unit| LOW.contains(unit)) {
                self.at += 6;
                let code = 0x10000 + ((first - HIGH.start) << 10) + (second - LOW.start);
                return char::from_u32(code).map_or(Escaped::Half, Escaped::Char);
            }
        }
        char::from_u32(first).map_or(Escaped::Half, Escaped::Char)
    }

    /// An octal escape of up to three digits whose first is `first`.
    fn octal(&mut self, first: char) -> char {
        let mut code = first.to_digit(8).unwrap_or(0);
        for _ in 0..2 {
            let Some(digit) = self.peek().and_then(|c| c.to_digit(8)).filter(|digit| code * 8 + digit <= MAX_OCTAL) else { break };
            code = code * 8 + digit;
            self.at += 1;
        }
        char::from_u32(code).unwrap_or('\0')
    }
}
