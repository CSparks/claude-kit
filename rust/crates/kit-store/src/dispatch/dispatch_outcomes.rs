//! The model family of a model name (`familyOf`, scripts/dispatch-outcomes.mjs). The cost summary stays JavaScript.

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

static FAMILY_IN_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^a-z])(opus|sonnet|haiku|fable)(?:[^a-z]|$)").expect("fixed pattern"));

/// sonnet, opus, haiku, fable, local-qwen, the lowercased name, or "unknown".
pub fn family_of(model: &str) -> String {
    let value = jstext::trim(model).to_lowercase();
    if value.is_empty() {
        return "unknown".to_string();
    }
    if value.starts_with("local-qwen") || value.starts_with("qwen") {
        return "local-qwen".to_string();
    }
    FAMILY_IN_ID.captures(&value).map(|c| c[1].to_string()).unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_read_from_ids_and_aliases() {
        assert_eq!(family_of("claude-sonnet-5-6"), "sonnet");
        assert_eq!(family_of(" Opus "), "opus");
        assert_eq!(family_of("qwen3-coder"), "local-qwen");
        assert_eq!(family_of("sonnetx"), "sonnetx");
        assert_eq!(family_of("gpt-4"), "gpt-4");
        assert_eq!(family_of(""), "unknown");
    }
}
