//! PostToolUse (Write|Edit): a hand edit inside a `.ai` store is linted and ingested at once (hooks/ingest-data.mjs).
//! It matters only for a file inside such a store and leaves first otherwise, starting nothing. Inside one, the lint,
//! the cache and the index are JavaScript that is not ported, so the JavaScript hook is started: a rare path, since
//! pre-write refuses hand writes of store items.

use hook_core::{Answer, Budget, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_base::paths;
use kit_base::runner::{run_program, Ending, Program};

pub const CHECK: &dyn Check = &IngestData;

const SCRIPT: [&str; 2] = ["hooks", "ingest-data.mjs"];

pub struct IngestData;

impl Check for IngestData {
    fn name(&self) -> &'static str {
        "ingest-data"
    }

    fn check_id(&self) -> &'static str {
        "ingest"
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        if !in_store(call, call.payload.file_path()) || call.time_is_up() {
            return Ok(Answer::pass());
        }
        let script = jspath::join(Style::native(), &[&call.kit_root, SCRIPT[0], SCRIPT[1]]);
        let payload = jstext::to_json(call.payload.value());
        let ran = run_program(&Program {
            program: "node",
            args: &[&script],
            cwd: &call.cwd,
            env: &call.env,
            stdin: Some(payload.as_bytes()),
            limit_ms: Some(u64::try_from(call.time_left().as_millis()).unwrap_or(u64::MAX)),
        });
        match ran.ending {
            Ending::Exited(Some(0)) => Ok(Answer::pass().note(&String::from_utf8_lossy(&ran.stderr))),
            // The core has stopped waiting; the stop-time refresh ingests the file.
            Ending::TimedOut => Ok(Answer::pass()),
            Ending::Exited(code) => Err(format!("{} ended with {code:?}: {}", SCRIPT[1], String::from_utf8_lossy(&ran.stderr)).into()),
            Ending::NotStarted(kind) => Err(format!("node could not be started: {kind}").into()),
        }
    }
}

/// True when `file` lies in the `.ai` folder of the project that owns it.
fn in_store(call: &Call, file: &str) -> bool {
    let style = Style::native();
    if !file.replace('\\', "/").split('/').any(|part| part.eq_ignore_ascii_case(".ai")) {
        return false;
    }
    let abs = jspath::resolve(style, &call.cwd, &[file]);
    let Some(root) = paths::store_root(&jspath::dirname(style, &abs)) else { return false };
    let store = jspath::join(style, &[&root, ".ai"]);
    abs.strip_prefix(&store).is_some_and(|rest| rest.starts_with(style.sep()))
}
