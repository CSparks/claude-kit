//! What the file will hold after the call, and what the gate reads of it. An Edit's payload carries only the
//! replacement, so markers, file length and string state are read from the file with the replacement applied.

use std::fs;

use serde_json::Value;

pub struct PostEdit {
    pub text: String,
    /// The 0-based line the fragment starts at in `text`; `None` when it cannot be placed.
    pub offset: Option<usize>,
    /// The `char` the fragment starts at in `text`; `None` also when an Edit's file cannot be read.
    pub char_at: Option<usize>,
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// `readable`: the file at `path` may be read. `fragment` is the content the payload carries.
pub fn post_edit(path: &str, tool_input: &Value, fragment: &str, readable: bool) -> PostEdit {
    let whole = tool_input.get("content").is_some_and(Value::is_string);
    let alone = PostEdit { text: fragment.to_string(), offset: Some(0), char_at: whole.then_some(0) };
    let Some(old) = tool_input.get("old_string").and_then(Value::as_str).filter(|_| !whole) else { return alone };
    let Some(current) = readable.then(|| fs::read(path).ok()).flatten() else { return alone };
    let current = lf(&String::from_utf8_lossy(&current));
    let old = lf(old);
    let new = lf(tool_input.get("new_string").and_then(Value::as_str).unwrap_or(""));
    let Some(at) = current.find(&old) else { return PostEdit { text: current, offset: None, char_at: None } };
    let line = current[..at].matches('\n').count();
    let char_at = current[..at].chars().count();
    let every = tool_input.get("replace_all").and_then(Value::as_bool).unwrap_or(false) && !old.is_empty();
    if every {
        let once = current.matches(&old).count() == 1;
        return PostEdit { text: current.replace(&old, &new), offset: once.then_some(line), char_at: once.then_some(char_at) };
    }
    PostEdit { text: format!("{}{new}{}", &current[..at], &current[at + old.len()..]), offset: Some(line), char_at: Some(char_at) }
}

impl PostEdit {
    /// `view` of the fragment, cut from the view of the whole file so a fragment that starts inside a comment or a
    /// string is read in that state.
    pub fn view_of(&self, fragment: &str, view: impl Fn(&str) -> Option<String>) -> Option<String> {
        match self.char_at {
            Some(at) if self.text != fragment => {
                view(&self.text).map(|whole| whole.chars().skip(at).take(lf(fragment).chars().count()).collect())
            }
            _ => view(fragment),
        }
    }
}
