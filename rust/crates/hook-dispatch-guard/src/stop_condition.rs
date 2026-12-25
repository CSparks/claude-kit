//! `stop-condition` (hooks/lib/stop-condition.mjs): a brief that orders measuring or tuning says when to stop. A warning.

use crate::text::pattern;

/// The JavaScript excludes "push sweep" with a lookbehind; here such a match is dropped.
fn orders_trial(text: &str) -> bool {
    pattern!(r"(?i)(?-u:\b)(?:measur(?:e|es|ing)|tun(?:e|es|ing)|sweep(?:s|ing)?|experiment(?:s|ing)?|benchmark(?:s|ing)?|calibrat(?:e|es|ing|ion))(?-u:\b)")
        .find_iter(text)
        .any(|found| {
            let sweep = found.as_str().to_ascii_lowercase().starts_with("sweep");
            !(sweep && text[..found.start()].to_ascii_lowercase().ends_with("push "))
        })
}

fn names_stop(text: &str) -> bool {
    pattern!(concat!(
        r"(?i)\[stop:|(?-u:\b)stop (?:when|once|after|if|at|as soon)(?-u:\b)|(?-u:\b)stop(?:ping)? (?:condition|rule|line)",
        r"|(?-u:\b)time[- ]?(?:box|limit|cap)",
        r"|(?-u:\b)(?:at most|no more than|no longer than|within) [0-9]+[{S}]*(?:s|sec|seconds|min|mins|minutes|h|hours|runs|trials|variants|rounds)(?-u:\b)",
        r"|(?-u:\b)[0-9]+[- ](?:minute|hour|run|trial) (?:limit|cap|budget)(?-u:\b)"
    ))
    .is_match(text)
}

pub(crate) fn stop_condition_warning(prompt: &str) -> Option<String> {
    (orders_trial(prompt) && !names_stop(prompt)).then(|| {
        "WARNING (no stop condition, KIT-T2170): this brief orders measuring or tuning and says no point to stop. Name one, for example [stop: once a variant beats the baseline by 2%, or after 20 minutes].".to_string()
    })
}
