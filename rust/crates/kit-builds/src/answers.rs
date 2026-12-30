//! One `builds` line and its answer.

use kit_broker::flags::Flags;
use kit_store::command::{Answer, Call, FAILED};

use crate::{cancel, ended, readout, run as runs, usage, wait, worker, WORKER};

fn said(text: &str) -> Answer {
    Answer { stdout: format!("{text}\n"), ..Answer::default() }
}

fn id_missing(flag: &str) -> Answer {
    Answer { stdout: String::new(), stderr: format!("builds {flag}: a run id is required (builds {flag} <run id>)\n"), code: runs::MISSING }
}

fn of_a_run(call: &Call, flags: &Flags) -> Answer {
    let id = |flag: &str| flags.value(flag).filter(|id| !id.is_empty());
    if let Some(id) = id("result") {
        runs::result(call, id)
    } else if flags.has("cancel") {
        id("cancel").map_or_else(|| id_missing("--cancel"), |id| cancel::answer(call, id))
    } else if flags.has("run") {
        runs::start(call, flags)
    } else {
        id_missing("--result")
    }
}

fn log(call: &Call) -> Answer {
    let args: Vec<String> = call.args.iter().filter(|arg| *arg != "--log").cloned().collect();
    match kit_build::log_reader::answer(&args, &call.env) {
        Ok(text) => said(&text),
        Err((code, why)) => Answer { stdout: String::new(), stderr: format!("{why}\n"), code },
    }
}

fn status(call: &Call, is_audit: bool) -> Answer {
    match readout::text(&call.cwd, &call.env, is_audit) {
        Ok(text) => said(&text),
        Err(why) => Answer { stdout: String::new(), stderr: format!("builds: the build records cannot be read: {why}\n"), code: FAILED },
    }
}

pub fn run(call: &Call) -> Option<Answer> {
    if let [first, path] = &call.args[..] {
        if first == WORKER {
            return Some(Answer { code: worker::work(path, &call.kit_root, &call.env), ..Answer::default() });
        }
    }
    let has = |flag: &str| call.args.iter().any(|arg| arg == flag);
    let flags = Flags::of(&call.args);
    Some(if has("--help") || has("-h") {
        said(&usage::help())
    } else if has("--run") || has("--result") || has("--cancel") {
        of_a_run(call, &flags)
    } else if has("--ended") {
        ended::answer(call, call.args.iter().skip_while(|arg| *arg != "--ended").nth(1).map(String::as_str))
    } else if has("--log") {
        log(call)
    } else if has("--wait") {
        wait::answer(call, &flags)
    } else if has("--broken") {
        said(&readout::broken(&call.env))
    } else {
        status(call, has("--audit"))
    })
}
