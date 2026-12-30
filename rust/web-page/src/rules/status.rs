//! The moves a ticket's own page offers. Closing one stays out of the page; the server decides what lands.

use super::lanes::{DOING, DONE, REVIEW, TODO};

#[derive(Clone, Copy, PartialEq)]
pub struct Step {
    pub to: &'static str,
    pub label: &'static str,
    pub is_primary: bool,
}

pub fn steps(status: &str) -> &'static [Step] {
    match status {
        TODO => &[Step { to: DOING, label: "Start", is_primary: true }],
        DOING => &[Step { to: REVIEW, label: "Submit for review", is_primary: true }, Step { to: TODO, label: "Back to To do", is_primary: false }],
        REVIEW => &[Step { to: DOING, label: "Send back", is_primary: false }],
        DONE => &[Step { to: DOING, label: "Reopen", is_primary: false }],
        _ => &[],
    }
}
