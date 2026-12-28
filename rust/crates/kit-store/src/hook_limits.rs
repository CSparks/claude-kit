//! The wall-clock limit of every hook run (hooks/lib/hook-limits.mjs).

use kit_base::Env;

pub const DEFAULT_LIMIT_MS: f64 = 15000.0;
pub const LONG_LIMIT_MS: f64 = 120000.0;
/// Of the two guards that wait while a build compiles what they would write: an edit, and a shell command that rewrites.
pub const EDIT_LIMIT_MS: f64 = 255000.0;
pub const LIMIT_ENV: &str = "CLAUDE_KIT_HOOK_LIMIT_MS";
const EDIT_HOOK: &str = "holder-beat.mjs";
const SHELL_HOOK: &str = "shell-hold.mjs";

const LONG_HOOKS: &[&str] = &[
    "agent-roster.mjs",
    "commit-gate.mjs",
    "crate-check.mjs",
    "flush.mjs",
    "framework-pin.mjs",
    "hand-write-detect.mjs",
    "housekeeping.mjs",
    "ingest-data.mjs",
    "orient.mjs",
    "orphan-reaper.mjs",
    "sync-data.mjs",
];

const FAIL_CLOSED_HOOKS: [&str; 1] = ["hand-write-detect.mjs"];

/// True when a hook ended at its limit refuses instead of failing open.
pub fn fails_closed(script: &str) -> bool {
    FAIL_CLOSED_HOOKS.contains(&script)
}

/// JavaScript `Number(text)` for the forms an environment variable can hold; NaN otherwise.
fn js_number(text: &str) -> f64 {
    let t = text.trim();
    if t.is_empty() {
        return 0.0;
    }
    let radix = match t.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 10,
    };
    if radix != 10 {
        return u64::from_str_radix(&t[2..], radix).map_or(f64::NAN, |n| n as f64);
    }
    match t {
        "Infinity" | "+Infinity" => f64::INFINITY,
        _ if t.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) => t.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// Milliseconds a hook may live, stdin read included.
pub fn hook_limit_ms(script: &str, env: &Env) -> f64 {
    let limit = env.get(LIMIT_ENV).map_or(f64::NAN, js_number);
    if limit > 0.0 {
        limit
    } else if script == EDIT_HOOK || script == SHELL_HOOK {
        EDIT_LIMIT_MS
    } else if LONG_HOOKS.contains(&script) {
        LONG_LIMIT_MS
    } else {
        DEFAULT_LIMIT_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_follow_the_list_and_the_override() {
        let none = Env::empty(false);
        let set = |value| Env::from_pairs([(LIMIT_ENV, value)]);
        assert_eq!(hook_limit_ms("flush.mjs", &none), LONG_LIMIT_MS);
        assert_eq!(hook_limit_ms("x.mjs", &none), DEFAULT_LIMIT_MS);
        assert_eq!((hook_limit_ms("holder-beat.mjs", &none), LONG_LIMIT_MS), (255000.0, 120000.0));
        assert_eq!(hook_limit_ms("shell-hold.mjs", &none), EDIT_LIMIT_MS);
        assert_eq!(hook_limit_ms("holder-beat.mjs", &set("250")), 250.0);
        assert_eq!(hook_limit_ms("flush.mjs", &set("250")), 250.0);
        assert_eq!(hook_limit_ms("x.mjs", &set("abc")), DEFAULT_LIMIT_MS);
        assert_eq!(hook_limit_ms("x.mjs", &set("-1")), DEFAULT_LIMIT_MS);
        assert!(fails_closed("hand-write-detect.mjs") && !fails_closed("flush.mjs"));
    }
}
