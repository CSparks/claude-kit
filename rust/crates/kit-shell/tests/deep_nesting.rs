//! A line with thousands of groups or substitutions is read in time that grows with its length: every check of every
//! session reads its command in one process. Whether a line is ambiguous does not depend on the depth. The command strings
//! are data and are never run.

use std::time::{Duration, Instant};

use kit_shell::command_leads::without_data_segment_arguments;
use kit_shell::js;
use kit_shell::shell_lexer::{lex, reason, LexOptions};
use kit_shell::shell_lexer_spans::ReadAhead;
use kit_shell::shell_segments::{readings, segments};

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
        ("unclosed on many lines", "echo \"$(\n".repeat(MANY)),
        ("the word case", format!("case {} ", "x".repeat(200)).repeat(2_500)),
        ("closed case statements", "case x in a) b;; *) c 'd';; esac\n".repeat(MANY)),
        ("arms", format!("case x in {} esac", "a) b;; ".repeat(MANY))),
        ("escaped quotes in ansi strings", r"a $'\'' ".repeat(MANY)),
        ("parameters", "a ${x:-".repeat(MANY)),
        ("parameters with quotes", "a \"${x%'b'}\" ".repeat(MANY)),
        ("arithmetic unclosed", "$((1 ".repeat(MANY)),
        ("heredocs", "a <<E\nb\nE\n".repeat(MANY)),
        ("heredocs unclosed", "a <<E\n".repeat(MANY)),
        ("heredocs unclosed, each of its own name", (0..MANY).map(|n| format!("a <<-E{n}\n")).collect()),
    ] {
        let start = Instant::now();
        without_data_segment_arguments(&text);
        assert!(start.elapsed() < LIMIT, "{name}: {:?}", start.elapsed());
        for shell in ["bash", "powershell"] {
            let start = Instant::now();
            segments(&text, shell);
            assert!(start.elapsed() < LIMIT, "{name} in {shell}: {:?}", start.elapsed());
            let start = Instant::now();
            readings(&text, shell);
            assert!(start.elapsed() < LIMIT, "{name} run by {shell}: {:?}", start.elapsed());
        }
    }
}

#[test]
fn the_word_case_leads_a_command_by_what_stands_right_before_it() {
    let leads = |before: &str| {
        let marks = lex(&format!("{before}case x in"), LexOptions::shell("bash")).marks;
        marks.iter().rev().find(|mark| mark.reason == reason::CASE_STATEMENT).and_then(|mark| mark.command)
    };
    for before in ["", "  ", "ls;", "ls &&  ", "(", "(ls) ", "echo a\n", "echo a \n  ", "do ", "ls; then\t", "{ ", "time  ", "if ", "ls; while ", "until\n"] {
        assert_eq!(leads(before), Some(true), "{before:?}");
    }
    for before in ["echo ", "undo ", "\u{e9}do ", "echo \u{1f600} ", "case "] {
        assert_eq!(leads(before), Some(false), "{before:?}");
    }
}

#[test]
fn a_quoted_substitution_is_read_the_same_however_deep_it_is() {
    for deep in [1, 4, 5, 6, 500] {
        let read = |inside: &str| segments(&format!("echo \"{}\" && rm a", nested("echo $(", deep, inside)), "bash");
        let plain = read("ls");
        assert!(!plain.ambiguous() && plain.parts.len() == 2 && plain.parts[1].text == " rm a", "{deep}");
        assert!(read("echo \"q\"").ambiguous(), "{deep}");
    }
}

/// What one scan remembers of the substitutions it passed is what a scan of each would say.
#[test]
fn a_remembered_answer_is_the_one_a_new_scan_gives() {
    const PIECES: [&str; 16] = ["$(", "$(", "$(", "(", ")", ")", ")", "\"", "'", " #", " ", "\n", "<<a", "\na\n", "\\", "b"];
    let mut seed = 7u64;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };
    let mut held = [0usize; 2];
    for _ in 0..40_000 {
        let text: String = (0..4 + next(24)).map(|_| PIECES[next(PIECES.len())]).collect();
        let units = js::units(&text);
        let mut ahead = ReadAhead::default();
        for at in (0..units.len()).filter(|&at| js::starts_with(&units, at, "$(")) {
            let fresh = ReadAhead::default().holds_quote(&units, at, b'\\');
            assert_eq!(ahead.holds_quote(&units, at, b'\\'), fresh, "at {at} of {text:?}");
            held[usize::from(fresh)] += 1;
        }
    }
    assert!(held.iter().all(|&count| count > 10_000), "{held:?}");
}

#[test]
fn of_a_line_in_doubt_the_lines_above_it_are_surely_run() {
    let run = |command: &str| readings(command, "bash").parts().map(|part| part.text.trim().to_string()).collect::<Vec<_>>();
    assert_eq!(run("a 'b c' && d"), ["a 'b c'", "d"]);
    for doubt in ["echo \"oops", "echo 'oops", "echo $(oops", "echo \"$(oops\"", "echo `oops", "case x in"] {
        assert_eq!(run(&format!("a; b\n{doubt}")), ["a", "b"], "{doubt}");
        assert!(run(&format!("a; {doubt}")).concat().is_empty(), "{doubt}");
        assert!(run(&format!("{doubt}\na")).concat().is_empty(), "{doubt}");
    }
    let (above, written) = (["a"], ["a", "(d \"e\"", ")", "b \"c\n\"$(d \"e\")\"\" f"]);
    assert_eq!(run("a\nb \"c\n$(d \"e\")\" f"), [&above[..], &written].concat(), "only the quotes inside quotes are in doubt");
    assert_eq!(run("a\nb \"c\n$(d \"e\" f"), ["a"], "the doubt stands in a quote that opens a line above");
    let beside = run("a\nb \"$(cat <<'X'\nsay \"c\nd\nX\n)\"\ne");
    assert!(beside.contains(&"e".to_string()) && !beside.contains(&"d".to_string()), "text of a heredoc is no command: {beside:?}");
}
