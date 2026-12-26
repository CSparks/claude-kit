//! The variables a shell line sets for itself. One named once by a plain assignment, with no command in its value,
//! reads as that value; any other stays as written.

use std::collections::HashMap;

use crate::segments::Segment;

fn name_of(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    (!name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then_some((name, value))
}

/// The values of the variables of the line that hold one thing wherever they are read.
pub fn assigned(segments: &[Segment]) -> HashMap<String, String> {
    let mut values: HashMap<String, String> = HashMap::new();
    let mut spoiled: Vec<String> = Vec::new();
    for segment in segments {
        let plain = segment.words.iter().all(|word| name_of(word).is_some());
        for word in &segment.words {
            match name_of(word) {
                Some((name, value)) if plain && !value.contains("$(") && !value.contains('`') => {
                    if values.insert(name.to_string(), value.to_string()).is_some() {
                        spoiled.push(name.to_string());
                    }
                }
                Some((name, _)) => spoiled.push(name.to_string()),
                // `read T`, `for T in`, `unset T`: the bare name can be set again.
                None => spoiled.push(word.clone()),
            }
        }
    }
    values.retain(|name, _| !spoiled.contains(name));
    values
}

/// `word` with a whole `$NAME` or `${NAME}` replaced by its value.
pub fn expanded(word: &str, values: &HashMap<String, String>) -> String {
    let name = word.strip_prefix("${").and_then(|rest| rest.strip_suffix('}')).or_else(|| word.strip_prefix('$'));
    name.and_then(|name| values.get(name)).cloned().unwrap_or_else(|| word.to_string())
}
