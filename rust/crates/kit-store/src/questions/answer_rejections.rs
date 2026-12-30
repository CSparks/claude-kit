//! Does an answer reject its question, or say it could not be followed (KIT-T2519)? Such an answer rules on nothing,
//! whatever instruction stands beside it. The words are those of hooks/lib/answer-rejections.json.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

const WORDS: &str = include_str!("../../../../../hooks/lib/answer-rejections.json");

struct Words {
    drop: Regex,
    patterns: Vec<Regex>,
}

fn words() -> &'static Words {
    static READ: OnceLock<Words> = OnceLock::new();
    READ.get_or_init(|| {
        let file: Value = serde_json::from_str(WORDS).expect("answer-rejections.json");
        let regex = |pattern: &Value| Regex::new(pattern.as_str().expect("a pattern")).expect("fixed pattern");
        Words { drop: regex(&file["drop"]), patterns: file["patterns"].as_array().expect("patterns").iter().map(regex).collect() }
    })
}

pub fn rejects(answer: &str) -> bool {
    let words = words();
    let spaced = answer.to_lowercase().replace(['\u{2018}', '\u{2019}'], "'").split_whitespace().collect::<Vec<_>>().join(" ");
    let text = words.drop.replace_all(&spaced, "");
    words.patterns.iter().any(|p| p.is_match(text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_that_reject_are_told_from_answers_that_rule() {
        let cases: Value = serde_json::from_str(include_str!("../../../../../hooks/answer-rejections-cases.json")).expect("the cases");
        for (key, wanted) in [("rejects", true), ("rules", false)] {
            let listed = cases[key].as_array().expect("a list");
            assert!(!listed.is_empty());
            for answer in listed {
                assert_eq!(rejects(answer.as_str().expect("words")), wanted, "{answer}");
            }
        }
    }
}
