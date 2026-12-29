//! A character class. A `[` inside one is a bracket, and `&&` or `--` have no meaning of their own.

use super::escape::Escaped;
use super::{named_set, Reader, Refused, Step, ANY, NOTHING};

enum Item {
    Char(char),
    Set(String),
    /// Half a surrogate pair, which no character is.
    Nothing,
}

fn code(c: char) -> String {
    format!("\\x{{{:x}}}", u32::from(c))
}

impl Reader {
    /// Reads the class after its opening bracket.
    pub(super) fn class(&mut self) -> Step {
        let negated = self.take("^");
        let mut body = String::new();
        loop {
            if self.take("]") {
                break;
            }
            let from = self.item()?;
            let ranged = self.peek() == Some('-') && self.chars.get(self.at + 1).is_some_and(|c| *c != ']');
            if !ranged {
                push(&mut body, &from);
                continue;
            }
            self.at += 1;
            let to = self.item()?;
            match (&from, &to) {
                (Item::Char(from), Item::Char(to)) if from > to => return Err(Refused::Invalid),
                (Item::Char(from), Item::Char(to)) => body.push_str(&format!("{}-{}", code(*from), code(*to))),
                // A range with a set at one end is that set, a dash and the other end.
                _ => {
                    push(&mut body, &from);
                    push(&mut body, &Item::Char('-'));
                    push(&mut body, &to);
                }
            }
        }
        match (body.is_empty(), negated) {
            (true, true) => self.out.push_str(ANY),
            (true, false) => self.out.push_str(NOTHING),
            (false, true) => self.out.push_str(&format!("[^{body}]")),
            (false, false) => self.out.push_str(&format!("[{body}]")),
        }
        Ok(())
    }

    fn item(&mut self) -> Result<Item, Refused> {
        let Some(c) = self.peek() else { return Err(Refused::Invalid) };
        self.at += 1;
        if c != '\\' {
            return Ok(Item::Char(c));
        }
        if let Some(set) = self.peek().and_then(named_set) {
            self.at += 1;
            return Ok(Item::Set(set));
        }
        if self.take("b") {
            return Ok(Item::Char('\u{8}'));
        }
        Ok(match self.character()? {
            Escaped::Char(c) => Item::Char(c),
            Escaped::Half => Item::Nothing,
        })
    }
}

fn push(body: &mut String, item: &Item) {
    match item {
        Item::Char(c) => body.push_str(&code(*c)),
        Item::Set(set) => body.push_str(set),
        Item::Nothing => {}
    }
}
