//! The variables a shell line sets for itself. One surely reads as its value: named once, by the assignment that is the
//! whole command just before its use, holding one word with nothing left to work out. Any other stays as written.

use std::collections::HashMap;

use crate::segments::{Segment, COMPUTED, LITERAL};

/// Commands that can set any variable.
const SETS_ANY: [&str; 3] = [".", "eval", "source"];
/// Variables a value may start with: they name a folder and leave the rest of the word as it is.
pub const FOLDERS: [&str; 4] = ["$HOME/", "${HOME}/", "$USERPROFILE/", "${USERPROFILE}/"];

struct Held {
    value: String,
    /// The segment that assigned it.
    at: usize,
}

#[derive(Default)]
pub struct Variables(HashMap<String, Held>);

impl Variables {
    /// The value `word`, a whole `$NAME` or `${NAME}` read in segment `at`, surely holds.
    pub fn expanded(&self, word: &str, at: usize) -> Option<String> {
        let name = word.strip_prefix("${").and_then(|rest| rest.strip_suffix('}')).or_else(|| word.strip_prefix('$'))?;
        self.0.get(name).filter(|held| held.at + 1 == at).map(|held| held.value.clone())
    }
}

fn leading_name(word: &str) -> &str {
    let end = word.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(word.len());
    &word[..end]
}

fn name_of(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    (!name.is_empty() && leading_name(name) == name).then_some((name, value))
}

/// The shell neither splits it, globs it nor finds more to expand in it.
fn one_word(value: &str) -> bool {
    let rest = FOLDERS.iter().find_map(|folder| value.strip_prefix(folder)).unwrap_or(value);
    !rest.contains(|c: char| c.is_whitespace() || matches!(c, '*' | '?' | '[' | '$' | '`' | COMPUTED | LITERAL))
}

/// The variables of the line that hold one thing wherever they are read after their assignment.
pub fn assigned(segments: &[Segment]) -> Variables {
    let mut held: HashMap<String, Held> = HashMap::new();
    let mut spoiled: Vec<String> = Vec::new();
    for (at, segment) in segments.iter().enumerate() {
        if segment.words.first().is_some_and(|lead| SETS_ANY.contains(&lead.as_str())) {
            return Variables::default();
        }
        // Alone, and run by the shell the line runs in whatever came before it.
        let plain = segment.words.len() == 1 && segment.targets.is_empty() && segment.sequenced;
        for word in &segment.words {
            match name_of(word) {
                Some((name, value)) if plain && one_word(value) => {
                    if held.insert(name.to_string(), Held { value: value.to_string(), at }).is_some() {
                        spoiled.push(name.to_string());
                    }
                }
                Some((name, _)) => spoiled.push(name.to_string()),
                // `read T`, `T+=x`, `T[0]=x`, `${T:=x}`: whatever name leads the word can be set again.
                None => {
                    let named = if word.contains('=') { word.trim_start_matches(['$', '{']) } else { word };
                    spoiled.push(leading_name(named).to_string());
                }
            }
        }
    }
    // A changed separator splits what would be one word.
    if held.contains_key("IFS") || spoiled.iter().any(|name| name == "IFS") {
        return Variables::default();
    }
    held.retain(|name, _| !spoiled.contains(name));
    Variables(held)
}
