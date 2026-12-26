//! A `cargo test` whose filter matches nearly every name (empty, `_`, one character) runs a whole suite (KIT-T2381).
//! A named test target (`--test controls`) is one file whatever its filter.

use kit_shell::shell_segments::{dequoted, segments, shell_tokens};

const TEST_SUBCOMMANDS: [&str; 2] = ["test", "t"];
const NAMED_TARGETS: [&str; 4] = ["--test", "--bin", "--example", "--bench"];
/// Flags of cargo and of the test binary whose next word is their value, not a filter.
const TAKES_VALUE: [&str; 14] = [
    "-p", "--package", "--features", "-F", "--profile", "-j", "--jobs", "--target", "--manifest-path", "--config", "-Z", "--exclude",
    "--test-threads", "--skip",
];
/// Words that may stand before `cargo` and still leave it the command run.
const LEADS: [&str; 4] = ["timeout", "env", "time", "nice"];
const BROAD_CHARS: usize = 1;

/// The filter of the first test run of `command` that matches nearly every name.
pub fn broad_filter(command: &str, shell: &str) -> Option<String> {
    segments(command, shell).parts.iter().find_map(|segment| {
        let words = shell_tokens(&segment.text);
        queued(&words).map_or_else(|| of_run(&words), |line| broad_filter(&line, shell))
    })
}

/// The command line a `builds --run "<command>"` call queues.
fn queued(words: &[String]) -> Option<String> {
    let at = words.iter().position(|word| word == "--run")?;
    words[..at].iter().any(|word| word.ends_with("builds")).then(|| words.get(at + 1).map(|line| dequoted(line)))?
}

fn of_run(words: &[String]) -> Option<String> {
    let cargo = words.iter().position(|word| matches!(dequoted(word).rsplit(['/', '\\']).next(), Some("cargo" | "cargo.exe")))?;
    let leads = |word: &String| word.contains('=') || LEADS.contains(&word.as_str()) || word.chars().all(|c| c.is_ascii_digit());
    if !words[..cargo].iter().all(leads) {
        return None;
    }
    let mut rest = words[cargo + 1..].iter().skip_while(|word| word.starts_with('+'));
    if !rest.next().is_some_and(|sub| TEST_SUBCOMMANDS.contains(&sub.as_str())) {
        return None;
    }
    // A redirection ends the arguments.
    let args: Vec<&String> = rest.take_while(|word| word.starts_with(['"', '\'']) || !word.contains(['<', '>'])).collect();
    if args.iter().any(|word| NAMED_TARGETS.contains(&word.as_str())) {
        return None;
    }
    let mut args = args.into_iter();
    while let Some(word) = args.next() {
        if TAKES_VALUE.contains(&word.as_str()) {
            args.next();
        } else if !word.starts_with('-') && dequoted(word).chars().count() <= BROAD_CHARS {
            return Some(dequoted(word));
        }
    }
    None
}
