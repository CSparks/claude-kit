//! The forms of `builds`, as its help and its refusals print them.

/// How long a run may take, waits in the build queue apart.
pub const DEFAULT_LIMIT_S: i64 = 1200;
/// The most a run with a reason may ask for.
pub const MAX_LIMIT_S: i64 = 7200;
/// How long a build of a run keeps its place in the queue, whatever the run's limit is.
pub const MOST_QUEUED_S: i64 = 7200;
/// Tells a command the end of the caller's wait, in whole seconds since 1970.
pub const WINDOW_END_ENV: &str = "CLAUDE_KIT_RUN_WINDOW_END";
const SECONDS_PER_HOUR: i64 = 3600;
pub const FORM: &str = "builds --run \"<command>\" --out <file> --timeout N --tool-timeout N";
const EXAMPLE: &str = "builds --run \"cd crates/foo && cargo test -p foo 2>&1 | tail -30\" --out crates/foo/target/test.txt --timeout 170 --tool-timeout 180";

fn notes() -> [String; 3] {
    [
        "--out is target/<file> relative to the directory you run in, or a file under the session scratchpad.".to_string(),
        "A cd, a pipe and a redirect go INSIDE the quoted command; nothing follows the call. When it ends, read the --out file.".to_string(),
        format!("A run is stopped after {DEFAULT_LIMIT_S} s. A run known to be longer (a full suite the maintainer approved) adds --limit N --why \"<reason>\", N at most {MAX_LIMIT_S}; the reason is recorded on the run, in finished.log and in builds --result. Time in the build queue does not count: a run keeps its place there for {} h after its call and its agent's turn ended, and leaves it when its agent is stopped for good or its session is closed.", MOST_QUEUED_S / SECONDS_PER_HOUR),
    ]
}

pub fn help() -> String {
    let forms = format!(
        "\
builds                         who is building on this machine: the budget, each hold, each waiter, broken crates
{FORM}
                               run a long command once in a process that outlives your turn; it waits once inside the call
builds --result <run id>       one read of a run: still running, or how it ended and the tail of its output
builds --ended [N]             the last N ended runs (default 10): run id, exit, time taken, agent, command
builds --cancel <run id>       end a queued or running run that this session started
builds --log [<project>] [--since 2h] [--failed]
                               the receipts: who waited for which build and how long, each build's wait, compile and result, totals
builds --wait \"<file>\"         one wait until no build compiles that file; an edit needs none, it waits by itself
builds --broken                the crates that do not compile, since when, last edited by whom
builds --audit                 the readout plus project settings asking for more cores than the budget
example: {EXAMPLE}"
    );
    let [out, inside, limit] = notes();
    let ended = "A run's end is one line in target/broker/finished.log: list them with builds --ended [N] and read one with builds --result <id>, never tail the log.";
    let window = format!("A runner that starts units one after another (a feed or census loop) reads {WINDOW_END_ENV} (epoch seconds: the end of this call's wait window) and must stop starting a unit whose expected seconds exceed what is left, so the run ends inside the window; a node runner calls unitFits from scripts/broker/run-window.mjs.");
    [forms.as_str(), &out, &inside, &limit, ended, &window].join("\n")
}

/// What a `--run` without a command is answered with.
pub fn command_missing() -> String {
    format!("builds --run: a command is required.\n  form:    {FORM} [--limit <s>]\n  example: {EXAMPLE}\n  {}", notes().join("\n  "))
}

/// Why a run's limit and its reason do not fit together.
pub fn limit_problem(limit: Option<&str>, why: &str) -> Option<String> {
    let seconds = limit.filter(|text| !text.is_empty()).map(kit_broker::js_value::text_number).filter(|seconds| seconds.is_finite());
    let Some((seconds, limit)) = seconds.zip(limit) else {
        return (!why.is_empty()).then(|| "--why is only for a --limit above the default".to_string());
    };
    if seconds > MAX_LIMIT_S as f64 {
        return Some(format!("--limit {limit} is over the {MAX_LIMIT_S} s ceiling"));
    }
    (seconds > DEFAULT_LIMIT_S as f64 && why.trim().is_empty()).then(|| format!("--limit {limit} raises the {DEFAULT_LIMIT_S} s default: add --why \"<reason>\" (it is recorded on the run)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raised_limit_needs_a_reason_and_has_a_ceiling() {
        assert_eq!([(None, ""), (Some("600"), ""), (Some("3600"), "full suite, approved")].map(|(limit, why)| limit_problem(limit, why)), [None, None, None]);
        let refused = |limit, why| limit_problem(limit, why).expect("refused");
        assert!(refused(Some("3600"), " ").contains("add --why") && refused(Some("7201"), "x").contains("ceiling") && refused(None, "x").contains("only for a --limit"));
    }
}
