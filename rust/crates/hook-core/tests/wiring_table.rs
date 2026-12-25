//! What runs on which event, printed for the JavaScript tests: `hooks.json` names no hook once the service answers. This test
//! prints what the file has to hold when the two differ.

use std::fs;

use hook_core::{wiring, Event};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../hooks/wiring-table.mjs");

/// The tools of `matcher` that `hook` runs for; a pattern is kept whole.
fn matcher_of(event: Event, matcher: &str, hook: &str) -> Option<String> {
    let runs = |subject: &str| wiring::hooks_for(event, subject).iter().any(|wired| wired.hook == hook);
    if matcher.is_empty() || matcher.contains(|c: char| !(c.is_ascii_alphanumeric() || "_|".contains(c))) {
        return wiring::runs_somewhere(hook).then(|| matcher.to_string());
    }
    let tools: Vec<&str> = matcher.split('|').filter(|tool| runs(tool)).collect();
    (!tools.is_empty()).then(|| tools.join("|"))
}

fn expected() -> String {
    let lines = Event::ALL.into_iter().flat_map(|event| wiring::every_line().filter(move |line| line.event == event));
    let mut rows: Vec<(Event, String, Vec<String>)> = Vec::new();
    for line in lines {
        let Some(matcher) = matcher_of(line.event, line.matcher, line.hook) else { continue };
        let hook = format!("{}{}", line.hook, if line.rules_apart { " --rules-apart" } else { "" });
        match rows.last_mut().filter(|(event, last, _)| (*event, last) == (line.event, &matcher)) {
            Some((_, _, hooks)) => hooks.push(hook),
            None => rows.push((line.event, matcher, vec![hook])),
        }
    }
    let rows: String = rows.iter().map(|(event, matcher, hooks)| format!("  ['{event}', '{matcher}', '{}'],\n", hooks.join(", "))).collect();
    format!(
        "// Which hooks run on which event, for the tests, made from rust/crates/hook-core/src/wiring.rs:
// `cargo test -p hook-core --test wiring_table` prints this file when the two differ.
//
//   WIRING_TABLE -> [{{ event, matcher, script, args }}]    as wiredHooks gives them; matcher is undefined for every tool. A hook
//                                                         that Rust alone has is named as its port is, with no script behind it

const LINES = [
{rows}];

export const WIRING_TABLE = LINES.flatMap(([event, matcher, hooks]) => hooks.split(', ').map((hook) => {{
  const [name, ...args] = hook.split(' ');
  return {{ event, matcher: matcher || undefined, script: `${{name}}.mjs`, args }};
}}));
"
    )
}

#[test]
fn the_printed_table_is_what_runs() {
    let held = fs::read_to_string(FILE).unwrap_or_default().replace("\r\n", "\n");
    let expected = expected();
    assert!(held == expected, "hooks/wiring-table.mjs has to hold:\n{expected}");
}
