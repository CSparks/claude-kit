//! What the build log is told of a build: one line when it asks for cores and one when it is over. A field whose value this
//! program does not know is left out. A log that cannot be written is said once on the error stream and changes nothing else.

use std::sync::atomic::{AtomicBool, Ordering};

use kit_base::jspath::{self, Style};
use kit_base::{paths, Env};
use kit_broker::slots::build_log::append;
use kit_broker::slots::build_slot_store::SLOT_PREFIX;
use kit_broker::slots::command_text::{cut, tool_text, without_plain_secrets};
use kit_broker::slots::iso_time::iso_string;
use serde_json::{json, Map, Value};

use crate::child::is_interrupted;
use crate::machine::now_ms;
use crate::origin::started_by;
use crate::output_watch::{error_code, Said};
use crate::queue::Outcome;
use crate::run::Build;
use crate::share::Share;
use crate::stale_link::is_link_failure;

const VERSION: u32 = 1;

/// Appends one line; the first that fails is reported.
fn write(env: &Env, record: Value) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let Value::Object(record) = record else { return };
    if let Err(error) = append(env, now_ms(), record) {
        if !SAID.swap(true, Ordering::Relaxed) {
            eprintln!("[build-log] this build is not in the build log, and goes on: {error}");
        }
    }
}

/// What was seen of a build at work.
#[derive(Default)]
pub struct Seen {
    pub compile_start: Option<i64>,
    /// When its cargo had read the sources.
    pub passed: Option<i64>,
    /// When the sources opened, with how long they were closed; for a round only from the build that ended it.
    pub opened: Option<(i64, i64)>,
    /// The crates cargo said it compiled, `None` where its output is not read.
    pub crates: Option<Vec<String>>,
    pub error: Option<String>,
    pub drive_full: bool,
    /// Cargo was told to be quiet, so where its lines end and those of the program it starts begin cannot be seen.
    pub blind: bool,
    /// The compiler's error lines and their sites, up to `ERRORS_KEPT`.
    pub errors: String,
    /// What failed links said of stale units, in order.
    pub linker: String,
}

const ERRORS_KEPT: usize = 64 * 1024;

impl Seen {
    /// Notes a line of the compiler or of cargo; what comes after the sources were read may be a program's. Of an error that
    /// cannot be told from a program's only the compiler's code is kept: a cargo that has named no crate may be quiet by a
    /// setting nobody looked for.
    pub fn note(&mut self, said: &Said) {
        if self.passed.is_some() {
            return;
        }
        if let Said::Error(text) | Said::Site(text) = said {
            if self.errors.len() < ERRORS_KEPT {
                self.errors.push_str(text);
                self.errors.push('\n');
            }
        }
        let of_a_link = match said {
            Said::Linker(text) => Some(text),
            Said::Error(text) => Some(text).filter(|text| is_link_failure(text)),
            _ => None,
        };
        if let Some(text) = of_a_link.filter(|_| self.linker.len() < ERRORS_KEPT) {
            self.linker.push_str(text);
            self.linker.push('\n');
        }
        match said {
            Said::Crate(name) if !self.blind => self.crates.get_or_insert_default().push(name.clone()),
            Said::Error(text) if self.error.is_none() => {
                let is_cargos = !self.blind && self.crates.as_ref().is_some_and(|crates| !crates.is_empty());
                self.error = if is_cargos { Some(cut(&without_plain_secrets(text))) } else { error_code(text) };
            }
            _ => {}
        }
    }
}

pub struct BuildLog<'a> {
    env: &'a Env,
    /// The fields both lines carry.
    of: Map<String, Value>,
}

impl<'a> BuildLog<'a> {
    /// Writes the start line of the build that asks for cores as `ticket`; `meta` is what its ticket carries.
    pub fn begin(build: &Build<'a>, ticket: &str, meta: &Map<String, Value>, share: Option<&Share>) -> BuildLog<'a> {
        let (env, style) = (build.env, Style::native());
        let top = paths::git_root(build.cwd, env);
        let tree = if top.is_empty() { build.cwd } else { top.as_str() };
        let of = json!({
            "kind": "build", "id": ticket, "v": VERSION, "runner": "rust", "project": jspath::basename(style, tree), "tree": tree, "cwd": build.cwd,
            "target_dir": meta.get("targetDir"), "kit": jspath::basename(style, &build.kit.root), "command": tool_text(build.tool, build.args, &build.judged.named),
            "writer": meta.get("writer"), "by": started_by(env), "hold": format!("{SLOT_PREFIX}{ticket}"),
        });
        let mut log = BuildLog { env, of: of.as_object().cloned().unwrap_or_default() };
        if let Some(targets) = meta.get("targets") {
            log.of.insert("targets".into(), targets.clone());
        }
        if let Some(share) = share {
            log.of.insert("key".into(), share.key.clone().into());
        }
        log.line("start", json!({}));
        log
    }

    fn line(&self, event: &str, more: Value) {
        let mut record = self.of.clone();
        record.insert("event".into(), event.into());
        record.insert("ts".into(), iso_string(now_ms()).into());
        record.extend(more.as_object().cloned().unwrap_or_default());
        write(self.env, Value::Object(record));
    }

    fn waited(outcome: &Outcome, starts: u32) -> Value {
        let by = outcome.waited;
        json!({
            "asked": iso_string(outcome.asked_ms), "waited_ms": by.total(), "programs_started_waiting": starts, "edits_waited_for": outcome.edits,
            "wait_by": { "folder": by.folder, "edit": by.edit, "cores": by.cores, "memory": by.memory, "admitted_edit": by.admitted, "quiet": by.quiet },
        })
    }

    /// The end line of a build that got no cores in its time.
    pub fn gave_up(&self, outcome: &Outcome, waiting_starts: u32, exit: i32) {
        let mut more = Self::waited(outcome, waiting_starts);
        more["result"] = "gave up".into();
        more["exit"] = exit.into();
        more["programs_started"] = self.env.starts().into();
        self.line("end", more);
    }

    /// The end line of a build whose queue could not be read or written.
    pub fn lost_its_queue(&self, exit: i32) {
        self.line("end", json!({ "result": "not started: the queue cannot be read or written", "exit": exit, "programs_started": self.env.starts() }));
    }

    /// The end line of a build that ran;`more` is what its hold and its round say of it.
    pub fn end(&self, mut more: Value, seen: &Seen, exit: i32) {
        let end = now_ms();
        let result = match exit {
            _ if seen.drive_full => "stopped, the drive is full",
            0 => "ok",
            _ if is_interrupted() => "interrupted",
            _ => "failed",
        };
        more["result"] = result.into();
        more["exit"] = exit.into();
        more["programs_started"] = self.env.starts().into();
        if exit != 0 && !seen.drive_full && !seen.blind {
            more["failed_in"] = if seen.passed.is_some() { "run" } else { "compile" }.into();
        }
        if let Some(at) = seen.compile_start {
            more["compile_start"] = iso_string(at).into();
            if !seen.blind {
                more["compile_end"] = iso_string(seen.passed.unwrap_or(end)).into();
            }
        }
        if let Some((at, closed_ms)) = seen.opened {
            more["doors_opened"] = iso_string(at).into();
            more["closed_ms"] = closed_ms.into();
        }
        if let Some(crates) = &seen.crates {
            more["crates_recompiled"] = json!(crates);
        }
        if let Some(error) = &seen.error {
            more["error"] = error.clone().into();
        }
        self.line("end", more);
    }

    /// What of the wait, the grant and the round the end line carries.
    pub fn of_grant(outcome: &Outcome, waiting_starts: u32, cores: i64, closed: i64) -> Value {
        let mut more = Self::waited(outcome, waiting_starts);
        more["cores"] = cores.into();
        more["doors_closed"] = iso_string(closed).into();
        more
    }
}
