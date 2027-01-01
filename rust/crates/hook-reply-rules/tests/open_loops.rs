//! Which listed loop rulings a later ruling ends: one that says the loop stops and names them (KIT-T2268). The port alone;
//! the JavaScript ends a loop only through `supersedes:`.

use hook_core::testing::TempDir;
use hook_reply_rules::open_work::open_loops;

const LOOP: &str = "RDG-D024";
const NEVER_IDLE: &str = "RDG-D276";

fn ruling(id: &str, date: &str, title: &str, body: &str) -> (String, String) {
    (format!("{id}-x.md"), format!("---\nid: {id}\ntitle: {title}\ndate: {date}\nsupersedes:\n---\n\n{body}\n"))
}

/// The loops in force in a project that lists `listed` and holds the two standing rulings and `later`.
fn in_force(listed: &str, later: &[(String, String)]) -> Vec<String> {
    let temp = TempDir::new("open-loops");
    temp.write("repo/.ai/config.yml", &format!("loop_rulings: [{listed}]\n"));
    let (amended, text) = ruling(LOOP, "2026-11-12", "The loop runs without stopping until Chris says stop", "");
    let standing = [
        (amended, format!("AMENDED (one part) BY {NEVER_IDLE} (Never stop working): the rest of this decision stands\n{text}")),
        ruling(NEVER_IDLE, "2026-12-10", "Never stop working while there is work", &format!("**Relates:** {LOOP}")),
    ];
    for (name, text) in standing.iter().chain(later) {
        temp.write(&format!("repo/.ai/decisions/{name}"), text);
    }
    open_loops(&temp.path("repo"))
}

fn both(later: &[(String, String)]) -> Vec<String> {
    in_force(&format!("{LOOP}, {NEVER_IDLE}"), later)
}

fn stop_ruling(title: &str, names: &str) -> [(String, String); 1] {
    [ruling("RDG-D318", "2026-12-24", title, &format!("**Relates:** {names} (he has said stop)"))]
}

const STOPS: &str = "The open-ended review loop stops; an asset gets five rounds";

#[test]
fn a_later_ruling_that_the_loop_stops_ends_the_loops_it_names() {
    assert_eq!(both(&[]), [LOOP, NEVER_IDLE]);
    assert!(both(&stop_ruling(STOPS, "RDG-D024 and RDG-D276")).is_empty());
    let summary = "---\nid: RDG-D318\ntitle: Five rounds\nsummary: Chris - stop the loop, then five rounds\ndate: 2026-12-24\n---\nRDG-D024\n";
    assert_eq!(both(&[("RDG-D318-x.md".to_string(), summary.to_string())]), [NEVER_IDLE]);
}

#[test]
fn a_loop_the_ruling_does_not_name_stays_in_force() {
    assert_eq!(both(&stop_ruling(STOPS, LOOP)), [NEVER_IDLE]);
    assert_eq!(both(&stop_ruling(STOPS, "RDG-D0241")), [LOOP, NEVER_IDLE]);
}

#[test]
fn words_that_do_not_stop_the_loop_end_nothing() {
    for title in [
        "Never stop the loop",
        "Do not stop the loop overnight",
        "The loop runs until Chris says stop",
        "The loop stops only when Chris says so",
        "A report when the loop stops",
        "Roads stop at the loop",
    ] {
        assert_eq!(both(&stop_ruling(title, "RDG-D024, RDG-D276")), [LOOP, NEVER_IDLE], "{title}");
    }
}

#[test]
fn a_loop_ruled_after_the_stop_is_in_force() {
    let [stop] = stop_ruling(STOPS, "RDG-D024, RDG-D500, RDG-D300, RDG-D319");
    let new = ruling("RDG-D500", "2026-12-26", "A new loop runs", "");
    let same_day = [ruling("RDG-D300", "2026-12-24", "A morning loop runs", ""), ruling("RDG-D319", "2026-12-24", "An evening loop runs", "")];
    let [morning, evening] = same_day;
    assert_eq!(in_force("RDG-D024, RDG-D500, RDG-D300, RDG-D319", &[stop, new, morning, evening]), ["RDG-D500", "RDG-D319"]);
}

#[test]
fn a_stop_ruling_replaced_later_ends_nothing() {
    let [stop] = stop_ruling(STOPS, LOOP);
    let replaces = "---\nid: RDG-D400\ntitle: The loop runs again\ndate: 2026-12-28\nsupersedes: RDG-D318\n---\n".to_string();
    assert_eq!(both(&[stop, ("RDG-D400-x.md".to_string(), replaces)]), [LOOP, NEVER_IDLE]);
}
