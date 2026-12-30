//! The four lanes of a board, which cards stand in each, and what a move from one to another takes.

use std::cmp::Reverse;

use crate::server::types::Ticket;

#[derive(PartialEq, Eq, Debug)]
pub struct Lane {
    pub status: &'static str,
    pub label: &'static str,
}

pub const TODO: &str = "todo";
pub const DOING: &str = "doing";
pub const REVIEW: &str = "review";
pub const DONE: &str = "done";
pub static LANES: [Lane; 4] = [
    Lane { status: TODO, label: "To do" },
    Lane { status: DOING, label: "In progress" },
    Lane { status: REVIEW, label: "Waiting on you" },
    Lane { status: DONE, label: "Done" },
];
pub const ALL_TYPES: &str = "all";
pub const TYPE_FILTERS: [(&str, &str); 4] = [(ALL_TYPES, "All"), ("bug", "Bug"), ("feature", "Feature"), ("tech-debt", "Tech-debt")];
pub const DONE_WINDOW_HOURS: u32 = 24;

fn place(status: &str) -> Option<usize> {
    LANES.iter().position(|lane| lane.status == status)
}

/// What a status is called on the page.
pub fn label(status: &str) -> String {
    place(status).map_or(status, |at| LANES[at].label).to_string()
}

#[derive(PartialEq, Debug)]
pub enum Plan {
    /// It is there already, a lane is unknown, or Done is one of them: Done takes and gives no card.
    Nothing,
    Direct,
    /// A move back says why.
    WithReason,
}

pub fn plan(from: &str, to: &str) -> Plan {
    match (place(from), place(to)) {
        _ if from == DONE || to == DONE => Plan::Nothing,
        (Some(from), Some(to)) if to > from => Plan::Direct,
        (Some(from), Some(to)) if to < from => Plan::WithReason,
        _ => Plan::Nothing,
    }
}

/// True for a move to an earlier lane, out of Done too.
pub fn is_back(from: &str, to: &str) -> bool {
    matches!((place(from), place(to)), (Some(from), Some(to)) if to < from)
}

/// The lanes the Move menu offers a card.
pub fn targets(from: &str) -> Vec<&'static Lane> {
    if from == DONE { Vec::new() } else { LANES.iter().filter(|lane| lane.status != DONE && lane.status != from).collect() }
}

/// The priority a card shows an edge for.
pub fn marker(priority: &str) -> Option<&str> {
    ["critical", "high"].contains(&priority).then_some(priority)
}

/// The letters of an id, then its number.
fn id_order(id: &str) -> (String, u64) {
    let digits = id.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    (id[..digits].to_string(), id[digits..].parse().unwrap_or_default())
}

/// Highest priority first, one the project does not know last.
pub fn by_priority(mut tickets: Vec<Ticket>, priorities: &[String]) -> Vec<Ticket> {
    let rank = |ticket: &Ticket| priorities.iter().position(|priority| *priority == ticket.priority).unwrap_or(priorities.len());
    tickets.sort_by_cached_key(|ticket| (rank(ticket), id_order(&ticket.id)));
    tickets
}

/// The last closed first. The times are ISO times of one zone, so their text is in order.
fn by_close(mut tickets: Vec<Ticket>) -> Vec<Ticket> {
    tickets.sort_by_cached_key(|ticket| (Reverse(ticket.closed_at.clone()), id_order(&ticket.id)));
    tickets
}

pub fn matches(ticket: &Ticket, words: &str) -> bool {
    let words = words.trim().to_lowercase();
    [&ticket.id, &ticket.title].iter().any(|text| text.to_lowercase().contains(&words))
}

/// The cards of each lane; `lane_of` says where a card stands.
pub fn board(tickets: &[Ticket], priorities: &[String], lane_of: impl Fn(&Ticket) -> String) -> Vec<(&'static Lane, Vec<Ticket>)> {
    let cards = |lane: &'static Lane| {
        let cards: Vec<Ticket> = tickets.iter().filter(|ticket| lane_of(ticket) == lane.status).cloned().collect();
        (lane, if lane.status == DONE { by_close(cards) } else { by_priority(cards, priorities) })
    };
    LANES.iter().map(cards).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(id: &str, status: &str, priority: &str, closed_at: Option<&str>) -> Ticket {
        Ticket { id: id.into(), kind: "bug".into(), status: status.into(), priority: priority.into(), title: format!("About {id}"), closed_at: closed_at.map(str::to_string) }
    }

    fn ids(tickets: &[Ticket]) -> Vec<&str> {
        tickets.iter().map(|ticket| ticket.id.as_str()).collect()
    }

    #[test]
    fn a_move_is_planned_by_the_order_of_the_lanes() {
        for (from, to, planned) in [
            (TODO, DOING, Plan::Direct),
            (TODO, REVIEW, Plan::Direct),
            (REVIEW, TODO, Plan::WithReason),
            (DOING, DOING, Plan::Nothing),
            (REVIEW, DONE, Plan::Nothing),
            (DONE, DOING, Plan::Nothing),
            ("parked", DOING, Plan::Nothing),
        ] {
            assert_eq!(plan(from, to), planned, "{from} {to}");
        }
        assert!(is_back(DONE, DOING) && is_back(DOING, TODO) && !is_back(DOING, REVIEW) && !is_back("parked", TODO));
        assert_eq!(targets(DOING).iter().map(|lane| lane.status).collect::<Vec<_>>(), [TODO, REVIEW]);
        assert!(targets(DONE).is_empty());
    }

    #[test]
    fn cards_stand_by_priority_then_number_and_closed_ones_by_time() {
        let priorities = ["high", "low"].map(str::to_string);
        let tickets = [
            ticket("K-T10", TODO, "low", None),
            ticket("K-T9", TODO, "low", None),
            ticket("K-T2", TODO, "odd", None),
            ticket("K-T11", TODO, "high", None),
            ticket("K-T3", DONE, "low", Some("2026-01-01T10:00:00Z")),
            ticket("K-T4", DONE, "low", None),
            ticket("K-T5", DONE, "low", Some("2026-01-02T10:00:00Z")),
        ];
        let lanes = board(&tickets, &priorities, |ticket| ticket.status.clone());
        assert_eq!(ids(&lanes[0].1), ["K-T11", "K-T9", "K-T10", "K-T2"]);
        assert_eq!(ids(&lanes[3].1), ["K-T5", "K-T3", "K-T4"]);
        assert!(matches(&tickets[0], " k-t10 ") && matches(&tickets[0], "ABOUT") && !matches(&tickets[0], "zz"));
    }
}
