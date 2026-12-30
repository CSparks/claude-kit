//! What can be mended in a refused questionnaire without judging its content: a "(Recommended)" said in an option's
//! description goes to that option's label, and the marked option of a single choice goes first.

use std::sync::LazyLock;

use hook_reply_rules::question_text::{description, header, label, list, question};
use kit_store::dispatch::question_checks::RECOMMENDED_MARKER;
use regex::Regex;
use serde_json::{json, Value};

fn is_marked(option: &Value) -> bool {
    label(option).trim().to_lowercase().starts_with(&RECOMMENDED_MARKER.to_lowercase())
}

fn name_of(asked: &Value, at: usize) -> String {
    let named = [header(asked), question(asked)].into_iter().find(|text| !text.is_empty());
    named.map_or_else(|| format!("question {}", at + 1), str::to_string)
}

/// The option to recommend, its label marked; None when the writer has to choose.
fn recommended(options: &mut [Value], name: &str, changes: &mut Vec<String>) -> Option<usize> {
    static MENTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\brecommended\b").expect("a fixed pattern"));
    if let Some(at) = options.iter().position(is_marked) {
        return Some(at);
    }
    let mut described = options.iter().enumerate().filter(|(_, option)| MENTION.is_match(description(option)));
    let (Some((at, _)), None) = (described.next(), described.next()) else { return None };
    let marked = format!("{RECOMMENDED_MARKER} {}", label(&options[at]).trim());
    changes.push(format!("\"{name}\": the marker moved from the description of \"{marked}\" to its label"));
    options[at]["label"] = json!(marked);
    Some(at)
}

/// A copy with the moves made, and one line for each.
pub fn fixed_questions(questions: &Value) -> (Value, Vec<String>) {
    let mut changes = Vec::new();
    let mut fixed = list(questions).to_vec();
    for (n, asked) in fixed.iter_mut().enumerate() {
        let name = name_of(asked, n);
        let is_single = !asked.get("multiSelect").and_then(Value::as_bool).unwrap_or(false);
        let Some(options) = asked.get_mut("options").and_then(Value::as_array_mut).filter(|options| !options.is_empty()) else { continue };
        let Some(at) = recommended(options, &name, &mut changes) else { continue };
        if is_single && at > 0 {
            changes.push(format!("\"{name}\": \"{}\" moved first", label(&options[at])));
            options[..=at].rotate_right(1);
        }
    }
    (Value::Array(fixed), changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_goes_to_the_label_and_the_option_goes_first() {
        let asked = json!([{ "header": "Kerb", "question": "Which?", "options": [
            { "label": "Low", "description": "Cheap." }, { "label": "Mid", "description": "Even." }, { "label": "High", "description": "Recommended: it holds." }
        ] }]);
        let (fixed, changes) = fixed_questions(&asked);
        let labels: Vec<&str> = fixed[0]["options"].as_array().unwrap().iter().map(label).collect();
        assert_eq!(labels, ["(Recommended) High", "Low", "Mid"]);
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(fixed_questions(&fixed).1.is_empty(), "a mended questionnaire needs nothing more");
    }

    #[test]
    fn two_recommendations_and_a_multiple_choice_are_left_to_the_writer() {
        let two = json!([{ "options": [{ "label": "A", "description": "recommended" }, { "label": "B", "description": "recommended" }] }]);
        assert_eq!(fixed_questions(&two), (two.clone(), Vec::new()));
        let many = json!([{ "multiSelect": true, "options": [{ "label": "A" }, { "label": "(recommended) B" }] }]);
        assert_eq!(fixed_questions(&many), (many.clone(), Vec::new()));
    }
}
