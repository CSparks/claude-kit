//! The keys of the `broker:` section that `t config set` may write, each with the value its reader takes
//! (scripts/broker/config-schema.mjs). `repos` is a list of maps and is edited by hand.

use kit_base::jstext;
use serde_json::Value;

use crate::js_value::{is_integer, text_number};

/// A whole number above this is no longer exact as a float.
const EXACT_MAX: f64 = 9_007_199_254_740_991.0;
const HOURS: u8 = 24;
const MINUTES: u8 = 60;

enum Kind {
    Text,
    Number,
    /// A whole number of 1 or more.
    Positive,
    Switch,
    List,
    OneOf(&'static [&'static str]),
    /// This word, or a value of the other kind.
    WordOr(&'static str, &'static Kind),
    /// A local time, HH:MM.
    Clock,
}

const KEYS: &[(&str, Kind)] = &[
    ("target_dir", Kind::Text),
    ("parallelism.jobs", Kind::WordOr("auto", &Kind::Positive)),
    ("parallelism.test_threads", Kind::Positive),
    ("verify_default", Kind::List),
    ("poll_ms", Kind::Number),
    ("coalesce_ms", Kind::Number),
    ("stall_kill_s", Kind::Number),
    ("writer_cap", Kind::Positive),
    ("command_timeout_multiple", Kind::Number),
    ("command_timeout_floor_s", Kind::Number),
    ("untracked_blocks", Kind::List),
    ("dirty_blocks", Kind::List),
    ("land_gate", Kind::OneOf(&["check", "affected", "full"])),
    ("patch_check", Kind::OneOf(&["touched", "workspace", "off"])),
    ("attribute_failures", Kind::Switch),
    ("recheck_deferred", Kind::Switch),
    ("affected.check", Kind::Text),
    ("affected.test", Kind::Text),
    ("affected.match", Kind::OneOf(&["word", "module"])),
    ("affected.mandatory", Kind::Switch),
    ("affected.conformance", Kind::Text),
    ("suite", Kind::List),
    ("suite_every", Kind::Positive),
    ("nightly_at", Kind::Clock),
    ("nightly", Kind::List),
    ("suite_max_landings", Kind::Positive),
    ("suite_max_hours", Kind::Number),
    ("suite_partitions", Kind::Positive),
    ("runner", Kind::OneOf(&["cargo", "nextest"])),
    ("incremental_keep_hours", Kind::WordOr("off", &Kind::Number)),
    ("batch_window_s", Kind::Number),
    ("check_tree", Kind::Switch),
    ("precheck", Kind::Switch),
    ("precheck_timeout_s", Kind::Positive),
    ("batch", Kind::Positive),
];

/// A number as the value it is printed as: whole ones without a point.
pub fn number_value(x: f64) -> Value {
    if is_integer(x) && x.abs() <= EXACT_MAX { Value::from(x as i64) } else { Value::from(x) }
}

fn is_clock(text: &str) -> bool {
    let part = |text: &str, most: u8| text.bytes().all(|b| b.is_ascii_digit()) && text.parse::<u8>().is_ok_and(|n| n < most);
    text.split_once(':').is_some_and(|(hour, minute)| hour.len() <= 2 && minute.len() == 2 && part(hour, HOURS) && part(minute, MINUTES))
}

fn is_blank(word: &str) -> bool {
    jstext::trim(word).is_empty()
}

fn value(kind: &Kind, path: &str, words: &[String]) -> Result<Value, String> {
    if let Kind::List = kind {
        let whole = !words.is_empty() && !words.iter().any(|word| is_blank(word));
        return if whole { Ok(Value::from(words)) } else { Err(format!("broker.{path} takes one or more non-empty values")) };
    }
    let [word] = words else { return Err(format!("broker.{path} takes one value (got {})", words.len())) };
    let must = |what: &str| Err(format!("broker.{path} must be {what} (got '{word}')"));
    let number = text_number(word);
    match kind {
        Kind::Text if is_blank(word) => Err(format!("broker.{path} must not be empty")),
        Kind::OneOf(known) if !known.contains(&word.as_str()) => must(&format!("one of {}", known.join(" | "))),
        Kind::Clock if !is_clock(word) => must("a local time HH:MM"),
        Kind::WordOr(known, other) if word != known => value(other, path, words),
        Kind::Number | Kind::Positive if !number.is_finite() || number < 0.0 => must("a number >= 0"),
        Kind::Positive if !is_integer(number) => must("an integer"),
        Kind::Positive if number < 1.0 => must(">= 1"),
        Kind::Number | Kind::Positive => Ok(number_value(number)),
        Kind::Switch => match word.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => must("true or false"),
        },
        _ => Ok(Value::from(word.as_str())),
    }
}

/// The value the words of a command line give the key `path`, which has no `broker.` before it. The error is the refusal.
pub fn coerce(path: &str, words: &[String]) -> Result<Value, String> {
    let Some((_, kind)) = KEYS.iter().find(|(known, _)| *known == path) else {
        let known: Vec<&str> = KEYS.iter().map(|(known, _)| *known).collect();
        return Err(format!("broker.{path} is not a key the broker reads; known: {}", known.join(", ")));
    };
    value(kind, path, words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_word_becomes_the_value_its_key_takes_or_is_refused() {
        let coerce = |path: &str, words: &[&str]| coerce(path, &words.iter().map(|word| (*word).to_string()).collect::<Vec<_>>());
        for (path, words, wanted) in [
            ("parallelism.jobs", &["auto"] as &[&str], json!("auto")),
            ("parallelism.jobs", &["4"], json!(4)),
            ("incremental_keep_hours", &["1.5"], json!(1.5)),
            ("precheck", &["false"], json!(false)),
            ("suite", &["a", "b c"], json!(["a", "b c"])),
            ("nightly_at", &["3:05"], json!("3:05")),
            ("runner", &["nextest"], json!("nextest")),
        ] {
            assert_eq!(coerce(path, words), Ok(wanted), "{path}");
        }
        for (path, words, said) in [
            ("batch", &["0"] as &[&str], "must be >= 1"),
            ("batch", &["1.5"], "must be an integer"),
            ("poll_ms", &["-1"], "must be a number >= 0"),
            ("poll_ms", &["1", "2"], "takes one value (got 2)"),
            ("nightly_at", &["24:00"], "HH:MM"),
            ("nightly_at", &["3:5"], "HH:MM"),
            ("runner", &["make"], "one of cargo | nextest"),
            ("target_dir", &[" "], "must not be empty"),
            ("suite", &[], "one or more"),
            ("repos", &["x"], "is not a key the broker reads; known: target_dir, "),
        ] {
            assert!(coerce(path, words).is_err_and(|why| why.contains(said)), "{path} {words:?}");
        }
    }
}
