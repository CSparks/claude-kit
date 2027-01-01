//! A line with thousands of groups or substitutions is read in time that grows with its length: every check of every
//! session reads its command in one process. The command strings are data and are never run.

use std::time::{Duration, Instant};

use kit_shell::command_leads::without_data_segment_arguments;
use kit_shell::lead_command_walk::MAX_NESTING;
use kit_shell::shell_segments::segments;

const MANY: usize = 20_000;
/// Far above what a linear reading takes in a debug build beside other builds, and far below a quadratic one.
const LIMIT: Duration = Duration::from_secs(6);

fn nested(opener: &str, deep: usize, inside: &str) -> String {
    format!("{}{inside}{}", opener.repeat(deep), ")".repeat(deep))
}

#[test]
fn thousands_of_groups_hold_no_reading_up() {
    for (name, text) in [
        ("unclosed", "echo $(".repeat(MANY)),
        ("closed", nested("echo $(", MANY, "ls")),
        ("groups", "(echo ".repeat(MANY)),
        ("quoted, unclosed", format!("echo \"{}\"", "a $(".repeat(MANY))),
        ("quoted, closed", format!("echo \"{}\"", nested("a $(", MANY, "ls"))),
        ("quote unclosed", format!("echo \"{}", "a $(".repeat(MANY))),
    ] {
        let start = Instant::now();
        without_data_segment_arguments(&text);
        assert!(start.elapsed() < LIMIT, "{name}: {:?}", start.elapsed());
        for shell in ["bash", "powershell"] {
            let start = Instant::now();
            segments(&text, shell);
            assert!(start.elapsed() < LIMIT, "{name} in {shell}: {:?}", start.elapsed());
        }
    }
}

#[test]
fn a_quoted_substitution_is_read_to_the_limit_and_ambiguous_past_it() {
    let quoted = |inside: &str| format!("echo \"{inside}\" && rm a");
    let ambiguous = |inside: &str| segments(&quoted(inside), "bash").ambiguous();
    assert!(!ambiguous(&nested("echo $(", MAX_NESTING, "ls")));
    assert!(ambiguous(&nested("echo $(", MAX_NESTING + 1, "ls")));
    // Only nesting counts: neither those side by side nor the brackets of a sum.
    for harmless in ["$(ls) ".repeat(MAX_NESTING * 3), format!("$(a {})", "$(b) ".repeat(MAX_NESTING * 3)), nested("$((1 + (", 1, "2") + ")))", "$(((((((1)))))))".to_string()] {
        assert!(!ambiguous(&harmless), "{harmless}");
    }
}
