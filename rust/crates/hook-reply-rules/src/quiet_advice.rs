//! What a Stop hold tells the session to do instead of asking while the quiet hours run (hooks/lib/quiet-advice.mjs).

use kit_base::{Clock, Env};

use crate::stop_rules_config::QuietHours;

/// The quiet-hours window when the gates' clock falls in it.
pub fn quiet_now(_root: &str, _env: &Env, _clock: Clock) -> Option<QuietHours> {
    todo!()
}

/// The instruction line for that window.
pub fn quiet_line(_hours: &QuietHours) -> String {
    todo!()
}

/// `day_lines` outside the quiet hours, the quiet line alone inside them.
pub fn ask_or_quiet(root: &str, day_lines: Vec<String>, env: &Env, clock: Clock) -> Vec<String> {
    quiet_now(root, env, clock).map_or(day_lines, |hours| vec![quiet_line(&hours)])
}
