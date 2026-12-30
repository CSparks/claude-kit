//! What a value beside a ticket is. Only the id of an item opens a ticket.

#[derive(PartialEq, Debug)]
pub enum Kind {
    Item,
    Commit,
    Text,
}

const ITEM_LETTERS: &str = "tdnqre";
/// How long a git hash is, cut and whole.
const HASH_LENGTH: std::ops::RangeInclusive<usize> = 7..=40;

fn is_item(value: &str) -> bool {
    let is_word = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric());
    let Some((key, last)) = value.rsplit_once('-') else { return false };
    let mut letters = last.chars();
    let is_numbered = letters.next().is_some_and(|c| ITEM_LETTERS.contains(c.to_ascii_lowercase())) && last.len() > 1 && letters.all(|c| c.is_ascii_digit());
    is_numbered && key.starts_with(|c: char| c.is_ascii_alphabetic()) && key.split('-').all(is_word)
}

pub fn kind_of(value: &str) -> Kind {
    let value = value.trim();
    if is_item(value) {
        Kind::Item
    } else if HASH_LENGTH.contains(&value.len()) && value.chars().all(|c| c.is_ascii_hexdigit()) {
        Kind::Commit
    } else {
        Kind::Text
    }
}

/// The key of the project an id belongs to: what stands before its last part.
pub fn key_of(id: &str) -> &str {
    let is_number = |last: &str| {
        let digits = last.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        digits.len() < last.len() && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
    };
    id.rsplit_once('-').filter(|(_, last)| is_number(last)).map_or(id, |(key, _)| key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_no_item() {
        for value in ["KIT-T148", "gg-d044", "FOO-BAR-T1", " A1-Q2 "] {
            assert_eq!(kind_of(value), Kind::Item, "{value}");
        }
        for value in ["fd2f925", "FD2F925a", &"a".repeat(40)] {
            assert_eq!(kind_of(value), Kind::Commit, "{value}");
        }
        for value in ["", "fd2f92", &"a".repeat(41), "KIT-T", "KIT-X1", "-T1", "KIT--T1", "1K-T1", "plan.md"] {
            assert_eq!(kind_of(value), Kind::Text, "{value}");
        }
    }

    #[test]
    fn the_key_stands_before_the_number() {
        assert_eq!(["KIT-T1", "FOO-BAR-T12", "NOPE", "a-1", "KIT-T"].map(key_of), ["KIT", "FOO-BAR", "NOPE", "a-1", "KIT-T"]);
    }
}
