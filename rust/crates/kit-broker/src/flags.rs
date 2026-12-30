//! The options of a command line: `--name value`, or `--name` alone when another option or nothing follows
//! (scripts/broker/cli.mjs).

use crate::js_value;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Given {
    Alone,
    Value(String),
    /// Named twice, which no option allows: its value is none.
    Twice,
}

pub struct Flags(Vec<(String, Given)>);

impl Flags {
    pub fn of(args: &[String]) -> Flags {
        let mut found: Vec<(String, Given)> = Vec::new();
        let mut words = args.iter().peekable();
        while let Some(word) = words.next() {
            let Some(name) = word.strip_prefix("--") else { continue };
            let value = words.next_if(|next| !next.starts_with("--")).map_or(Given::Alone, |value| Given::Value(value.clone()));
            match found.iter_mut().find(|(known, _)| known == name) {
                Some((_, given)) => *given = Given::Twice,
                None => found.push((name.to_string(), value)),
            }
        }
        Flags(found)
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|(known, _)| known == name)
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(known, _)| known == name).and_then(|(_, given)| match given {
            Given::Value(value) => Some(value.as_str()),
            _ => None,
        })
    }

    /// The number an option gives, `None` for zero and for what is no number.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.value(name).map(js_value::text_number).filter(|number| *number != 0.0 && !number.is_nan())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_takes_the_word_after_it_unless_that_is_an_option() {
        let flags = Flags::of(&["--run", "cargo test -- --nocapture", "--timeout", "170", "--limit", "--why", "--out", "a", "--out", "b"].map(str::to_string));
        assert_eq!((flags.value("run"), flags.number("timeout")), (Some("cargo test -- --nocapture"), Some(170.0)));
        assert!(flags.has("limit") && flags.value("limit").is_none() && flags.value("why").is_none());
        assert_eq!(flags.value("out"), None, "one named twice");
    }
}
