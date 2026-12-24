//! Checks that run after another one of the same event (hooks/lib/riders.mjs). `hooks.json` names none of them; the
//! check a rider follows is its carrier.

use std::fs;
use std::io;
use std::time::{Duration, SystemTime};

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::turn_state;

use crate::payload::Event;

const WEB_UI_EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rider {
    pub event: Event,
    pub carrier: &'static str,
    /// The script's name without `.mjs`.
    pub hook: &'static str,
    /// At most once in this time on the machine, `None` for every time.
    pub every: Option<Duration>,
}

const fn rider(event: Event, carrier: &'static str, hook: &'static str, every: Option<Duration>) -> Rider {
    Rider { event, carrier, hook, every }
}

pub const RIDERS: &[Rider] = &[
    rider(Event::SessionStart, "orient", "web-ui-ensure", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "web-ui-ensure", Some(WEB_UI_EVERY)),
    rider(Event::PostToolUse, "broken-crate-notice", "web-ui-ensure", Some(WEB_UI_EVERY)),
    rider(Event::Stop, "flush", "web-ui-ensure", Some(WEB_UI_EVERY)),
    rider(Event::UserPromptSubmit, "capture-prompt", "asked-capture", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "uat-due-notice", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "capability-stale-notice", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "reply-shape-notice", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "habit-reminder-notice", None),
    rider(Event::UserPromptSubmit, "capture-prompt", "check-fault-notice", None),
    rider(Event::PostToolUse, "broken-crate-notice", "asked-capture", None),
    rider(Event::Stop, "flush", "asked-gate", None),
    rider(Event::Stop, "flush", "closing-reply-gate", None),
    rider(Event::Stop, "flush", "idle-stop-gate", None),
    rider(Event::SubagentStop, "agent-roster", "blocks-hit-check", None),
];

/// The riders of a carrier on an event, in order.
pub fn riders_for(event: Event, carrier: &str) -> impl Iterator<Item = &'static Rider> + '_ {
    RIDERS.iter().filter(move |r| r.event == event && r.carrier == carrier)
}

/// The user's id as the JavaScript names the state folder after it; `None` on Windows.
pub(crate) fn uid(env: &Env) -> Option<u32> {
    #[cfg(unix)]
    return fs::metadata(env.home_dir()).ok().map(|home| std::os::unix::fs::MetadataExt::uid(&home));
    #[cfg(not(unix))]
    {
        let _ = env;
        None
    }
}

/// True when the rider has not run in its time; records this run. The stamp file is the JavaScript launcher's too.
pub fn due_now(rider: &Rider, env: &Env, now: SystemTime) -> bool {
    let Some(every) = rider.every else { return true };
    let dir = turn_state::state_dir(env, uid(env));
    let stamp = jspath::join(Style::native(), &[&dir, &format!("rider-{}.mjs.stamp", rider.hook)]);
    let touched = || -> io::Result<bool> {
        let last = fs::metadata(&stamp)?.modified()?;
        if now.duration_since(last).is_ok_and(|age| age >= every) {
            fs::OpenOptions::new().write(true).open(&stamp)?.set_modified(now)?;
            return Ok(true);
        }
        Ok(false)
    };
    touched().unwrap_or_else(|_| {
        // An unwritable state folder lets the rider run every time.
        let _ = fs::create_dir_all(&dir).and_then(|()| fs::write(&stamp, ""));
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use crate::wiring;

    #[test]
    fn a_carrier_names_its_riders_in_order() {
        let names: Vec<&str> = riders_for(Event::UserPromptSubmit, "capture-prompt").map(|r| r.hook).collect();
        assert_eq!(
            names,
            ["web-ui-ensure", "asked-capture", "uat-due-notice", "capability-stale-notice", "reply-shape-notice", "habit-reminder-notice", "check-fault-notice"]
        );
        assert_eq!(riders_for(Event::Stop, "capture-prompt").count(), 0);
    }

    #[test]
    fn every_carrier_is_wired_once_for_all_tools_and_no_rider_is_wired() {
        for rider in RIDERS {
            let lines = wiring::wired().filter(|w| w.event == rider.event && w.hook == rider.carrier && w.matcher.is_empty()).count();
            assert_eq!(lines, 1, "{rider:?}");
            assert!(!wiring::wired().any(|w| w.hook == rider.hook), "{rider:?} would run twice");
        }
    }

    #[test]
    fn a_throttled_rider_waits_its_time_out() {
        let dir = TempDir::new("riders");
        let env = Env::from_pairs([("CLAUDE_KIT_TURN_STATE", dir.path("state").as_str())]);
        let rider = riders_for(Event::Stop, "flush").next().unwrap();
        let start = SystemTime::now();
        assert!(due_now(rider, &env, start));
        assert!(std::path::Path::new(&dir.path("state/rider-web-ui-ensure.mjs.stamp")).exists());
        assert!(!due_now(rider, &env, start + Duration::from_secs(5)));
        assert!(due_now(rider, &env, start + Duration::from_secs(12)));
        assert!(!due_now(rider, &env, start + Duration::from_secs(13)));
        assert!(due_now(riders_for(Event::SessionStart, "orient").next().unwrap(), &env, start), "no time given: every start");
    }
}
