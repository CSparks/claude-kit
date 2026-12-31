//! Checks that run after another one of the same event. `hooks.json` names none of them; the check a rider follows is its
//! carrier. `tests/javascript.rs` holds the table to hooks/legacy/lib/riders.mjs without the riders in `wiring::RETIRED`.

use crate::payload::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rider {
    pub event: Event,
    pub carrier: &'static str,
    /// The script's name without `.mjs`.
    pub hook: &'static str,
}

const fn rider(event: Event, carrier: &'static str, hook: &'static str) -> Rider {
    Rider { event, carrier, hook }
}

pub const RIDERS: &[Rider] = &[
    rider(Event::UserPromptSubmit, "capture-prompt", "asked-capture"),
    rider(Event::UserPromptSubmit, "capture-prompt", "uat-due-notice"),
    rider(Event::UserPromptSubmit, "capture-prompt", "capability-stale-notice"),
    rider(Event::UserPromptSubmit, "capture-prompt", "reply-shape-notice"),
    rider(Event::UserPromptSubmit, "capture-prompt", "habit-reminder-notice"),
    rider(Event::UserPromptSubmit, "capture-prompt", "check-fault-notice"),
    rider(Event::PostToolUse, "broken-crate-notice", "asked-capture"),
    rider(Event::Stop, "flush", "asked-gate"),
    rider(Event::Stop, "flush", "closing-reply-gate"),
    rider(Event::Stop, "flush", "idle-stop-gate"),
    rider(Event::SubagentStop, "agent-roster", "blocks-hit-check"),
];

/// The riders of a carrier on an event, in order.
pub fn riders_for(event: Event, carrier: &str) -> impl Iterator<Item = &'static Rider> + '_ {
    RIDERS.iter().filter(move |r| r.event == event && r.carrier == carrier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiring;

    #[test]
    fn a_carrier_names_its_riders_in_order() {
        let names: Vec<&str> = riders_for(Event::UserPromptSubmit, "capture-prompt").map(|r| r.hook).collect();
        assert_eq!(
            names,
            ["asked-capture", "uat-due-notice", "capability-stale-notice", "reply-shape-notice", "habit-reminder-notice", "check-fault-notice"]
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
}
