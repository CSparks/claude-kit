//! The review-lapse rule (scripts/t/lapse-rule.mjs): a ticket in `review` longer than `LAPSE_DAYS` with no maintainer
//! feedback since it entered review is lapsed. Ticket text in, verdict out.

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::identity::DEFAULT_USER;
use kit_base::jstext;
use kit_base::time::MS_PER_DAY;
use regex::Regex;

use super::frontmatter::{field, split_frontmatter};
use super::js_text::{date_parse, JS_SPACE};
use super::md_body::section_range;

pub const LAPSE_DAYS: i64 = 14;
pub const LAPSE_LABEL: &str = "lapsed";
pub const HUMAN_MARK: &str = "(human)";

pub fn lapse_note() -> String {
    format!("lapsed: {LAPSE_DAYS}d in review, no maintainer feedback (KIT-D107)")
}

const HUMAN_KINDS: &[&str] = &["asked again", "capture", "inbox"];

static EVENT_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let s = JS_SPACE;
    Regex::new(&format!(
        r"^[-*]{s}*\[([0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}})(?:[ T]([0-9]{{2}}:[0-9]{{2}}))?\]{s}*(?:\(([^)]+)\){s}*)?([^\n\r\u{{2028}}\u{{2029}}]*)$"
    ))
    .ok()
});
static AUTHOR_LEAD: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^@?([A-Za-z0-9_-]+):").ok());
static ENTERS_REVIEW: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(&format!("→{JS_SPACE}*review(?-u:\\b)")).ok());

struct Event {
    ms: Option<i64>,
    kind: String,
    detail: String,
}

/// Lower-cased names that count as the maintainer: the resolved `user`, `user`, `maintainer` and `extra`.
pub fn human_aliases(user: &str, extra: &[&str]) -> HashSet<String> {
    [user, DEFAULT_USER, "maintainer"].iter().chain(extra).map(|name| name.to_lowercase()).collect()
}

fn history_events(rest: &str) -> Vec<Event> {
    let lines: Vec<&str> = rest.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let (Some((start, end)), Some(pattern)) = (section_range(&lines, "History"), EVENT_LINE.as_ref()) else {
        return Vec::new();
    };
    lines[start..end]
        .iter()
        .filter_map(|line| {
            let found = pattern.captures(line)?;
            let time = found.get(2).map_or("00:00", |m| m.as_str());
            Some(Event {
                ms: date_parse(&format!("{}T{time}:00Z", &found[1])),
                kind: found.get(3).map_or("note", |m| m.as_str()).to_lowercase(),
                detail: jstext::trim(&found[4]).to_string(),
            })
        })
        .collect()
}

fn is_review_entry(event: &Event) -> bool {
    event.kind == "status" && ENTERS_REVIEW.as_ref().is_some_and(|p| p.is_match(&event.detail))
}

fn is_human_event(event: &Event, humans: &HashSet<String>) -> bool {
    if HUMAN_KINDS.contains(&event.kind.as_str()) || (event.kind == "status" && event.detail.ends_with(HUMAN_MARK)) {
        return true;
    }
    let lead = AUTHOR_LEAD.as_ref().and_then(|p| p.captures(&event.detail));
    lead.is_some_and(|found| humans.contains(&found[1].to_lowercase()))
}

/// The time the ticket last entered review.
pub fn review_entry_ms(rest: &str) -> Option<i64> {
    history_events(rest).iter().rev().find(|e| is_review_entry(e)).and_then(|e| e.ms)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub status: String,
    pub eligible: bool,
    pub idle_days: f64,
    pub feedback: bool,
    pub reason: String,
}

fn refused(status: &str, reason: String) -> Verdict {
    Verdict { status: status.to_string(), eligible: false, idle_days: 0.0, feedback: false, reason }
}

pub fn lapse_verdict(text: &str, now_ms: i64, humans: &HashSet<String>) -> Verdict {
    let Some(parts) = split_frontmatter(text) else {
        return refused("", "no frontmatter".to_string());
    };
    let status = field(parts.fm, "status");
    if status != "review" {
        return refused(&status, format!("status is '{status}', not review"));
    }
    let events = history_events(parts.rest);
    let entry_at = events.iter().rposition(is_review_entry);
    let entry = match entry_at {
        Some(at) => events[at].ms,
        None => date_parse(&field(parts.fm, "updated")),
    };
    let Some(entry) = entry else {
        return refused(&status, "no review entry time".to_string());
    };
    let feedback = events[entry_at.map_or(0, |at| at + 1)..].iter().any(|e| is_human_event(e, humans));
    let idle_days = (now_ms - entry) as f64 / MS_PER_DAY as f64;
    let over = idle_days > LAPSE_DAYS as f64;
    let reason = if feedback {
        "maintainer feedback since entering review".to_string()
    } else if over {
        String::new()
    } else {
        format!("{}d in review (needs more than {LAPSE_DAYS}d)", jstext::number_text(idle_days.floor()))
    };
    Verdict { status, eligible: over && !feedback, idle_days, feedback, reason }
}
