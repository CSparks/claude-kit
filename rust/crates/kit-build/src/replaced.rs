//! A writer's later build that compiles all an earlier waiting one asked takes that one's place in line, and the earlier
//! one ends. Only a build that compiles and runs nothing can be replaced: its caller reads the same compile's result.

use kit_broker::slots::queue_order::text;
use serde_json::Value;

use crate::share::{KEY, TARGETS};

/// The ticket field of a build that runs nothing.
pub const COMPILE_ONLY: &str = "compileOnly";

fn targets(ticket: &Value) -> impl Iterator<Item = &str> {
    ticket.get(TARGETS).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

/// Whether `later` compiles all that `earlier` waits to compile, for the writer that asked for it.
fn covers(later: &Value, earlier: &Value) -> bool {
    !text(earlier, "writer").is_empty()
        && text(later, "writer") == text(earlier, "writer")
        && !text(earlier, KEY).is_empty()
        && text(later, KEY) == text(earlier, KEY)
        && earlier[COMPILE_ONLY] == true
        && text(earlier, "ts") < text(later, "ts")
        && targets(earlier).all(|one| targets(later).any(|other| other == one))
}

/// The name of the first ticket in line that `own`, not queued yet, replaces.
pub fn place_of<'a>(tickets: &'a [Value], own: &Value) -> Option<&'a str> {
    tickets.iter().find(|one| covers(own, one)).map(|one| text(one, "name"))
}

/// The command of the later build that replaces the queued `own`.
pub fn replaced_by<'a>(tickets: &'a [Value], own: &Value) -> Option<&'a str> {
    tickets.iter().find(|one| covers(one, own)).map(|one| text(one, "label"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ticket(name: &str, writer: &str, ts: &str, compile_only: bool, targets: &[&str]) -> Value {
        json!({ "name": name, "label": name, "writer": writer, "ts": ts, KEY: "k", TARGETS: targets, COMPILE_ONLY: compile_only })
    }

    #[test]
    fn a_later_build_of_the_same_writer_that_covers_an_earlier_compile_replaces_it() {
        let earlier = ticket("1", "s|a", "01", true, &["--lib", "--test=aim"]);
        let line = [earlier.clone()];
        for (later, replaces) in [
            (ticket("2", "s|a", "02", true, &["--lib", "--test=aim"]), true),
            (ticket("2", "s|a", "02", false, &["--lib", "--test=aim", "--test=roll"]), true),
            (ticket("2", "s|a", "02", true, &["--test=aim"]), false),
            (ticket("2", "s|b", "02", true, &["--lib", "--test=aim"]), false),
        ] {
            assert_eq!(place_of(&line, &later), replaces.then_some("1"), "{later}");
            assert_eq!(replaced_by(&[later.clone()], &earlier), replaces.then_some("2"), "{later}");
        }
        let ran = ticket("1", "s|a", "01", false, &["--lib"]);
        assert_eq!(place_of(&[ran], &ticket("2", "s|a", "02", true, &["--lib"])), None, "a test run is asked for its results");
    }
}
