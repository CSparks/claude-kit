//! Where the words that are searched for stand in a text.

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The text in pieces, each with whether it is one of `words`, in any letter case.
pub fn pieces(text: &str, words: &str) -> Vec<(String, bool)> {
    let wanted: Vec<char> = words.trim().chars().map(lower).collect();
    if wanted.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let letters: Vec<char> = text.chars().collect();
    let (mut pieces, mut plain, mut at) = (Vec::new(), String::new(), 0);
    while at < letters.len() {
        let found = letters.get(at..at + wanted.len()).filter(|part| part.iter().zip(&wanted).all(|(have, want)| lower(*have) == *want));
        let Some(found) = found else {
            plain.push(letters[at]);
            at += 1;
            continue;
        };
        if !plain.is_empty() {
            pieces.push((std::mem::take(&mut plain), false));
        }
        pieces.push((found.iter().collect(), true));
        at += wanted.len();
    }
    if !plain.is_empty() {
        pieces.push((plain, false));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_found_and_no_letter_is_lost() {
        let of = |text: &str, words: &str| pieces(text, words).iter().map(|(text, is_hit)| if *is_hit { format!("[{text}]") } else { text.clone() }).collect::<String>();
        assert_eq!(of("The lane, the Lane", " lane "), "The [lane], the [Lane]");
        assert_eq!((of("aaa", "aa"), of("Ünter", "ü"), of("x", ""), of("", "x")), ("[aa]a".into(), "[Ü]nter".into(), "x".into(), String::new()));
    }
}
