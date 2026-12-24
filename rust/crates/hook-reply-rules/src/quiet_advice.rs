//! What a Stop hold tells the session to do instead of asking while the quiet hours run (hooks/lib/quiet-advice.mjs).

use kit_base::{Clock, Env};

use crate::stop_rules_config::{in_quiet_hours, now_date, quiet_hours, QuietHours};

/// The quiet-hours window when the gates' clock falls in it.
pub fn quiet_now(root: &str, env: &Env, clock: Clock) -> Option<QuietHours> {
    let hours = quiet_hours(root)?;
    in_quiet_hours(Some(&hours), now_date(env, clock)).then_some(hours)
}

/// The instruction line for that window.
pub fn quiet_line(hours: &QuietHours) -> String {
    format!(
        "Quiet hours ({}, RDG-D277): no questionnaire now. Decide each reversible choice yourself and record it in its ticket and the morning rollup, park the rest with the work around it done, and keep working.",
        hours.label
    )
}

/// `day_lines` outside the quiet hours, the quiet line alone inside them.
pub fn ask_or_quiet(root: &str, day_lines: Vec<String>, env: &Env, clock: Clock) -> Vec<String> {
    quiet_now(root, env, clock).map_or(day_lines, |hours| vec![quiet_line(&hours)])
}
