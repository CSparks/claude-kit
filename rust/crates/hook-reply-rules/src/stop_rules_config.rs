//! The `.ai/config.yml` knobs of the closing-reply, idle-stop and quiet-hours gates (hooks/lib/stop-rules-config.mjs).
//! Flat keys, read fail-open.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Clock, Env};
use kit_store::tickets::js_text::date_parse;

use crate::js::pattern;

pub const QUIET_REASON: &str =
    "no questionnaire time: do the work that needs no feedback, decide reversible choices and record them, park the rest";
const QUIET_DEFAULT: &str = "23:00-09:00";
const MINUTES_PER_HOUR: u32 = 60;
const HOURS_PER_DAY: u32 = 24;
const SECONDS_PER_DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosingLimits {
    pub words: u64,
    pub lines: u64,
    pub bullets: u64,
    pub bullet_words: u64,
}

/// The limit a reply he asked to expand is judged by.
pub const NO_LIMIT: u64 = u64::MAX;

pub const CLOSING_DEFAULTS: ClosingLimits = ClosingLimits { words: 120, lines: 8, bullets: 5, bullet_words: 30 };

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuietHours {
    /// Minutes after local midnight.
    pub start: u32,
    pub end: u32,
    /// The window as written, "23:00-09:00".
    pub label: String,
    pub emergency: bool,
}

fn config_text(root: &str) -> String {
    let path = jspath::join(Style::native(), &[root, ".ai", "config.yml"]);
    std::fs::read(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

/// The value of a flat `key:` line, "" without one. `key` is a name of this module.
fn scalar(text: &str, key: &str) -> String {
    let source = format!(r#"(?m)^{key}:[ \t]*["']?([^"'#\r\n]*?)["']?[ \t]*(?:#[^\r\n]*)?\r?$"#);
    let found = regex::Regex::new(&source).ok().and_then(|re| re.captures(text).map(|m| jstext::trim(&m[1]).to_string()));
    found.unwrap_or_default()
}

fn positive(value: &str, fallback: u64) -> u64 {
    let read = match value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, 16).ok().map(|n| n as f64),
        None => value.parse::<f64>().ok(),
    };
    read.filter(|n| n.is_finite() && n.fract() == 0.0 && *n > 0.0).map_or(fallback, |n| n as u64)
}

pub fn closing_limits(root: &str) -> ClosingLimits {
    let text = config_text(root);
    let limit = |key: &str, fallback| positive(&scalar(&text, key), fallback);
    ClosingLimits {
        words: limit("closing_reply_max_words", CLOSING_DEFAULTS.words),
        lines: limit("closing_reply_max_lines", CLOSING_DEFAULTS.lines),
        bullets: limit("closing_reply_max_bullets", CLOSING_DEFAULTS.bullets),
        bullet_words: CLOSING_DEFAULTS.bullet_words,
    }
}

fn minutes_of(clock: &str) -> Option<u32> {
    let found = pattern!(r"^(\d{1,2}):(\d{2})$").captures(jstext::trim(clock))?;
    let (hour, minute): (u32, u32) = (found[1].parse().ok()?, found[2].parse().ok()?);
    (hour < HOURS_PER_DAY && minute < MINUTES_PER_HOUR).then_some(hour * MINUTES_PER_HOUR + minute)
}

fn window_of(value: &str) -> Option<(u32, u32)> {
    let mut parts = value.split('-');
    Some((minutes_of(parts.next()?)?, minutes_of(parts.next()?)?))
}

/// `None` when the project turns quiet hours off.
pub fn quiet_hours(root: &str) -> Option<QuietHours> {
    let text = config_text(root);
    let mut value = scalar(&text, "quiet_hours");
    if pattern!(r"(?i)^(?:off|none|false)$").is_match(&value) {
        return None;
    }
    if window_of(&value).is_none() {
        value = QUIET_DEFAULT.to_string();
    }
    let (start, end) = window_of(&value)?;
    let emergency = !scalar(&text, "quiet_hours_emergency").eq_ignore_ascii_case("false");
    Some(QuietHours { start, end, label: value, emergency })
}

/// Whether the local time of `at` falls in the window.
pub fn in_quiet_hours(hours: Option<&QuietHours>, at: Clock) -> bool {
    let Some(hours) = hours else {
        return false;
    };
    let local = at.now_ms.div_euclid(1000) + i64::from(at.utc_offset_secs);
    let now = (local.rem_euclid(SECONDS_PER_DAY) / i64::from(MINUTES_PER_HOUR)) as u32;
    if hours.start <= hours.end {
        now >= hours.start && now < hours.end
    } else {
        now >= hours.start || now < hours.end
    }
}

pub fn loop_rulings(root: &str) -> Vec<String> {
    let text = config_text(root);
    let Some(found) = pattern!(r"(?m)^loop_rulings:[ \t]*\[([^\]]*)\]").captures(&text) else {
        return Vec::new();
    };
    found[1]
        .split(',')
        .map(|item| pattern!(r#"^["']|["']$"#).replace_all(jstext::trim(item), "").into_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

/// The gates' clock: the call's, with its instant replaced by `CLAUDE_KIT_NOW` (ISO or epoch milliseconds) when set.
pub fn now_date(env: &Env, clock: Clock) -> Clock {
    let raw = env.non_empty("CLAUDE_KIT_NOW").unwrap_or("");
    let parsed = if raw.bytes().all(|b| b.is_ascii_digit()) {
        raw.parse::<i64>().ok()
    } else {
        // A date with a time and no zone is local time; a date alone is UTC.
        let zoned = raw.ends_with('Z') || raw.get(10..).is_some_and(|rest| rest.is_empty() || rest.contains(['+', '-']));
        date_parse(raw).map(|at| if zoned { at } else { at - i64::from(clock.utc_offset_secs) * 1000 })
    };
    Clock { now_ms: parsed.unwrap_or(clock.now_ms), ..clock }
}
