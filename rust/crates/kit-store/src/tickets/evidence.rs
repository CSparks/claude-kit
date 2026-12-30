//! Whether a ticket's text names a test, a test run or a commit that shows its work is done, or says why there is none.

use std::sync::LazyLock;

use regex::Regex;

static SAID: LazyLock<[Regex; 9]> = LazyLock::new(|| {
    [
        r"(?i)\[no-test:\s*[^\]]+\]",
        r"(?i-u)\b[\w./-]+\.(?:test|spec)\.[a-z]+\b",
        r"(?i-u)\btests?[\\/][\w./-]+",
        r"(?i)\b(?:npm|pnpm|yarn)\s+test\b",
        r"(?i)\bnode\s+--test\b",
        r"(?i)\b(?:pytest|go\s+test|cargo\s+test|jest|vitest|mocha)\b",
        r"(?i)\b\d+\s+(?:pass(?:ed|ing)|tests? pass)",
        r"(?i)\bsuite green\b",
        r"\b[0-9a-f]{7,40}\b",
    ]
    .map(|source| Regex::new(source).expect("fixed pattern"))
});

pub fn has_evidence(text: &str) -> bool {
    SAID.iter().any(|said| said.is_match(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_a_run_a_commit_or_a_reason_counts() {
        for text in ["scripts/a.test.mjs", "tests/a.rs", "cargo  test", "12 passed", "Suite green", "fixed in 1a2b3c4", "[no-test: words only]"] {
            assert!(has_evidence(text), "{text}");
        }
        for text in ["", "tested by hand", "[no-test:]", "a testing ground", "12 criteria"] {
            assert!(!has_evidence(text), "{text}");
        }
    }
}
