//! Which commits an earlier assistant reply of the session already named by sha (hooks/lib/announced-landings.mjs).

use kit_base::jsjson;
use kit_store::frameworks::assistant_text::assistant_text_of;
use serde_json::Value;

use crate::js::pattern;
use crate::landed_commits::Commit;
use crate::turn_transcript::{content_of, read_text, role_of};

/// Every 7 to 40 digit hex token of a text, lower-cased.
pub fn shas_in(text: &str) -> Vec<String> {
    pattern!(r"(?i)\b[0-9a-f]{7,40}\b").find_iter(text).map(|m| m.as_str().to_lowercase()).collect()
}

fn assistant_texts(transcript_lines: &[&str]) -> Vec<String> {
    transcript_lines
        .iter()
        .filter_map(|line| jsjson::parse(line).ok())
        .filter(|entry| role_of(entry) == Some("assistant"))
        .map(|entry| assistant_text_of(content_of(&entry).unwrap_or(&Value::Null)))
        .collect()
}

/// The tokens of every assistant entry except the last, the reply being judged.
pub fn shas_named_before(transcript_lines: &[&str]) -> Vec<String> {
    let texts = assistant_texts(transcript_lines);
    texts[..texts.len().saturating_sub(1)].iter().flat_map(|text| shas_in(text)).collect()
}

fn is_named(commit: &Commit, named: &[String]) -> bool {
    let sha = commit.sha.to_lowercase();
    named.iter().any(|token| sha.starts_with(token))
}

/// The landings whose full sha no named token is a prefix of.
pub fn unannounced(mut landed: Vec<Commit>, named: &[String]) -> Vec<Commit> {
    landed.retain(|commit| !is_named(commit, named));
    landed
}

/// The landings whose sha the reply text names anywhere.
pub fn named_in_reply(mut landed: Vec<Commit>, reply: &str) -> Vec<Commit> {
    let named = shas_in(reply);
    landed.retain(|commit| is_named(commit, &named));
    landed
}

/// `unannounced` against a transcript file; an unreadable one names nothing.
pub fn unannounced_in(transcript_file: &str, landed: Vec<Commit>) -> Vec<Commit> {
    let Some(text) = read_text(transcript_file) else {
        return landed;
    };
    let lines: Vec<&str> = text.split('\n').filter(|line| !line.is_empty()).collect();
    unannounced(landed, &shas_named_before(&lines))
}
