//! The one command that makes a refused hand Edit of an existing ticket (hooks/lib/store-write-verb.mjs): the verb for
//! the part the Edit touches, with the item's id filled in.

use std::fs;

use serde_json::Value;

use crate::pattern::lazy;

const DRAFT: &str = "<draft holding the whole new section>";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExactVerb {
    /// `frontmatter`, or the `## <Section>` heading above the Edit's old text.
    pub part: String,
    pub command: String,
}

fn section_verb(heading: &str, id: &str) -> Option<String> {
    Some(match heading.to_lowercase().as_str() {
        "description" => format!("t edit {id} --section Description --file {DRAFT}"),
        "plan" => format!("t edit {id} --section Plan --file {DRAFT}"),
        "notes" => format!("t notes {id} \"<prose>\" (append) | t edit {id} --section Notes --file {DRAFT} (replace)"),
        "acceptance criteria" => format!("t criterion {id} \"<text>\" (add) | t tick {id} <ordinal|match> (check one off)"),
        "history" => "(History is stamped by the t verbs; no hand edit)".to_string(),
        _ => return None,
    })
}

/// `None` when the Edit's old text is not in the file, the id is unknown, or the part has no single verb (a Write of
/// the whole file gets the folder's menu).
pub fn exact_verb(file: &str, tool_input: Option<&Value>) -> Option<ExactVerb> {
    let input = tool_input?;
    let old = input.get("old_string")?.as_str().filter(|s| !s.is_empty())?;
    if input.get("content").is_some_and(Value::is_string) {
        return None;
    }
    let text = String::from_utf8_lossy(&fs::read(file).unwrap_or_default()).into_owned();
    let at = text.find(old)?;
    let id = lazy!(r"(?m)^id:[ \t]*({NS}+)").captures(&text)?[1].to_string();
    let close = text
        .strip_prefix("---")
        .and_then(|rest| lazy!(r"(?m)^---{S}*$").find(rest).map(|m| m.start() + 3));
    if close.is_some_and(|close| at < close + 3) {
        return lazy!(r"(?m)^status:")
            .is_match(old)
            .then(|| ExactVerb { part: "frontmatter".to_string(), command: format!("t status {id} <state>") });
    }
    let heading = lazy!(r"(?m)^## ([^\n\r]+?){S}*$").captures_iter(&text[..at]).last()?[1].to_string();
    let command = section_verb(&heading, &id)?;
    Some(ExactVerb { part: heading, command })
}
