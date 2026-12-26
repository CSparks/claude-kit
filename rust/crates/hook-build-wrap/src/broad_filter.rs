//! A `cargo test` that names no test runs a whole suite (KIT-T2381): a filter that matches nearly every name (empty,
//! `_`, one character), or no filter at all. A named test target (`--test controls`) is one file whatever its filter.

use kit_shell::shell_segments::{dequoted, segments, shell_tokens};

const TEST_SUBCOMMANDS: [&str; 2] = ["test", "t"];
const NAMED_TARGETS: [&str; 4] = ["--test", "--bin", "--example", "--bench"];
/// Flags of cargo and of the test binary whose next word is their value, not a filter.
const TAKES_VALUE: [&str; 17] = [
    "-p", "--package", "--features", "-F", "--profile", "-j", "--jobs", "--target", "--manifest-path", "--config", "-Z", "--exclude",
    "--test-threads", "--skip", "--color", "--message-format", "--format",
];
/// Words that may stand before `cargo` and still leave it the command run.
const LEADS: [&str; 4] = ["timeout", "env", "time", "nice"];
/// With one of these no test runs.
const RUNS_NONE: [&str; 4] = ["--no-run", "--list", "--help", "-h"];
/// The maintainer's words, or the scheduled run: what lets a run with no name through.
const SIGNOFF: &str = "[tests-signoff:";
const PERIODIC: &str = "[tests: periodic batch]";
const BROAD_CHARS: usize = 1;

/// Why the first test run of `command` that names no test is a whole suite.
pub fn broad_filter(command: &str, shell: &str) -> Option<String> {
    let approved = command.contains(PERIODIC)
        || command.split(SIGNOFF).skip(1).any(|words| words.split_once(']').is_some_and(|(words, _)| !words.trim().is_empty()));
    whole_suite(command, shell, approved)
}

fn whole_suite(command: &str, shell: &str, approved: bool) -> Option<String> {
    segments(command, shell).parts.iter().find_map(|segment| {
        let words = shell_tokens(&segment.text);
        queued(&words).map_or_else(|| of_run(&words, approved), |line| whole_suite(&line, shell, approved))
    })
}

/// The command line a `builds --run "<command>"` call queues.
fn queued(words: &[String]) -> Option<String> {
    let at = words.iter().position(|word| word == "--run")?;
    words[..at].iter().any(|word| word.ends_with("builds")).then(|| words.get(at + 1).map(|line| dequoted(line)))?
}

fn of_run(words: &[String], approved: bool) -> Option<String> {
    let cargo = words.iter().position(|word| matches!(dequoted(word).rsplit(['/', '\\']).next(), Some("cargo" | "cargo.exe")))?;
    let leads = |word: &String| word.contains('=') || LEADS.contains(&word.as_str()) || word.chars().all(|c| c.is_ascii_digit());
    if !words[..cargo].iter().all(leads) {
        return None;
    }
    let mut rest = words[cargo + 1..].iter().skip_while(|word| word.starts_with('+'));
    if !rest.next().is_some_and(|sub| TEST_SUBCOMMANDS.contains(&sub.as_str())) {
        return None;
    }
    // A redirection or a comment ends the arguments.
    let ends = |word: &str| word.starts_with('#') || (!word.starts_with(['"', '\'']) && word.contains(['<', '>']));
    let args: Vec<&str> = rest.map(String::as_str).take_while(|word| !ends(word)).collect();
    let has = |flag: &str| args.contains(&flag);
    let library = has("--lib");
    let named = NAMED_TARGETS.iter().any(|flag| has(flag));
    if named && !library {
        return None;
    }
    let mut filters = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if NAMED_TARGETS.contains(word) || TAKES_VALUE.contains(word) {
            words.next();
        } else if !word.starts_with('-') {
            filters.push(dequoted(word));
        }
    }
    if let Some(broad) = filters.iter().find(|filter| filter.chars().count() <= BROAD_CHARS).filter(|_| !named) {
        return Some(format!("the test filter \"{broad}\" matches nearly every name"));
    }
    let skips = args.iter().any(|word| *word == "--skip" || word.starts_with("--skip="));
    let runs = !RUNS_NONE.iter().any(|flag| has(flag));
    if !filters.is_empty() || approved || !runs {
        None
    } else if library {
        Some("the library tests run with no test or module name".to_string())
    } else if skips {
        Some("the run is filtered only by --skip".to_string())
    } else {
        Some("the whole crate's tests run with no test or module name".to_string())
    }
}
