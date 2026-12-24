//! The landing gate's compile check built with the feature set its tests use (scripts/broker/gate-check.mjs).

use kit_base::jstext;

const INLINE: &str = "--features=";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateChecks {
    /// The check the landing gate runs.
    pub gate: String,
    /// Checks that run with the suite.
    pub scheduled: Vec<String>,
}

fn is_flag(token: Option<&str>) -> bool {
    matches!(token, Some("--features" | "-F"))
}

/// `String(x).trim().split(/\s+/)`: blank text is one empty token.
fn tokens(text: &str) -> Vec<String> {
    let trimmed = jstext::trim(text);
    if trimmed.is_empty() {
        return vec![String::new()];
    }
    trimmed.split(jstext::is_space).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

fn features_of(tokens: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let after_flag = i > 0 && is_flag(Some(&tokens[i - 1]));
        let Some(value) = (if after_flag { Some(token.as_str()) } else { token.strip_prefix(INLINE) }) else { continue };
        for feature in value.split(|c| c == ',' || jstext::is_space(c)).filter(|f| !f.is_empty()) {
            if !out.iter().any(|f| f == feature) {
                out.push(feature.to_string());
            }
        }
    }
    out
}

fn with_features(tokens: &[String], features: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut at = None;
    for (i, token) in tokens.iter().enumerate() {
        if is_flag(Some(token)) || token.starts_with(INLINE) {
            at.get_or_insert(kept.len());
        } else if !(i > 0 && is_flag(Some(&tokens[i - 1]))) {
            kept.push(token.clone());
        }
    }
    if !features.is_empty() {
        let at = at.unwrap_or(kept.len());
        kept.splice(at..at, ["--features".to_string(), features.join(",")]);
    }
    kept
}

/// `expand` gives the tokens a cargo alias in the test prefix expands to.
pub fn gate_checks(
    check: &str,
    test_prefix: &str,
    expand: impl Fn(&str) -> Result<Option<Vec<String>>, String>,
) -> Result<GateChecks, String> {
    let check_tokens = tokens(check);
    let mut test_tokens = tokens(test_prefix);
    test_tokens.extend(expand(test_prefix)?.unwrap_or_default());
    let check_features = features_of(&check_tokens);
    let test_features = features_of(&test_tokens);
    if check_features.is_empty() && test_features.is_empty() {
        return Ok(GateChecks { gate: check.to_string(), scheduled: Vec::new() });
    }
    let moved = check_features.iter().any(|f| !test_features.contains(f));
    Ok(GateChecks {
        gate: with_features(&check_tokens, &test_features).join(" "),
        scheduled: if moved { vec![check.to_string()] } else { Vec::new() },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checks(check: &str, test: &str) -> (String, Vec<String>) {
        let found = gate_checks(check, test, |_| Ok(None)).expect("checks");
        (found.gate, found.scheduled)
    }

    #[test]
    fn the_gate_takes_the_tests_features() {
        assert_eq!(checks("cargo check --workspace", "cargo test"), ("cargo check --workspace".into(), vec![]));
        assert_eq!(checks("cargo check -F a,b --all-targets", "cargo test --features a").0, "cargo check --features a --all-targets");
        assert_eq!(checks("cargo check -F a,b", "cargo test --features a").1, ["cargo check -F a,b"]);
        assert_eq!(checks("cargo check --features=a", "cargo test"), ("cargo check".into(), vec!["cargo check --features=a".into()]));
        assert_eq!(checks("cargo check", "cargo test --features=z"), ("cargo check --features z".into(), vec![]));
    }

    #[test]
    fn an_alias_adds_its_features() {
        let found = gate_checks("cargo check", "cargo t", |_| Ok(Some(vec!["--features".into(), "dev".into()]))).expect("checks");
        assert_eq!(found.gate, "cargo check --features dev");
    }
}
