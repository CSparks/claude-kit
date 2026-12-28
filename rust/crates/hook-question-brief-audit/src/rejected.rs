//! An answer that rejects its question, or says it could not be followed, rules on nothing (KIT-T2519). The words are
//! those of hooks/lib/answer-rejections.json, which `t decide` reads too.

use std::sync::OnceLock;

use hook_core::Call;
use regex::Regex;
use serde_json::Value;

const WORDS: &str = include_str!("../../../../hooks/lib/answer-rejections.json");
const SHOWN_CHARS: usize = 200;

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

pub(crate) fn rejects(answer: &str) -> bool {
    let words = words();
    let spaced = answer.to_lowercase().replace(['\u{2018}', '\u{2019}'], "'").split_whitespace().collect::<Vec<_>>().join(" ");
    let text = words.drop.replace_all(&spaced, "");
    words.patterns.iter().any(|p| p.is_match(text.trim()))
}

/// What the agent reads when an answer of this call rejects its question; empty when every answer rules.
pub(crate) fn note(call: &Call) -> String {
    let answers = call.payload.tool_response().and_then(|r| r.get("answers")).and_then(Value::as_object);
    let rejecting = answers.into_iter().flatten().filter_map(|(question, answer)| answer.as_str().filter(|a| rejects(a)).map(|a| (question, a)));
    let mut lines: Vec<String> = rejecting.map(|(question, answer)| format!("  \"{}\" answered: \"{}\"", crate::head(question, SHOWN_CHARS), crate::head(answer, SHOWN_CHARS))).collect();
    if lines.is_empty() {
        return String::new();
    }
    lines.insert(0, "NOT A RULING (KIT-T2519): this answer rejects its question or says it could not be followed, so it settles nothing, any instruction beside it included.".to_string());
    lines.push("Ask that question again, with a plainer summary above it and each option shown on a real example, before anything is built, recorded or re-recorded on it. `t decide` refuses a decision that quotes this answer until the new one is in the draft.".to_string());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_told_apart_as_the_decision_writer_tells_them() {
        let cases: Value = serde_json::from_str(include_str!("../../../../hooks/answer-rejections-cases.json")).expect("the cases");
        for (key, wanted) in [("rejects", true), ("rules", false)] {
            let listed = cases[key].as_array().expect("a list");
            assert!(!listed.is_empty());
            for answer in listed {
                assert_eq!(rejects(answer.as_str().expect("words")), wanted, "{answer}");
            }
        }
    }
}
