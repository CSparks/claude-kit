//! `POST /command/<name>`: a command line answered by the code its program would run, with the folder and the variables of the
//! caller ([`kit_service_link::command`]).

use std::panic::{self, AssertUnwindSafe};

use kit_base::Clock;
use kit_service_link::command::{call_of, is_served, told, SWEEP};
use kit_store::command::{Answer, Call};
use serde_json::json;

use crate::event::Reply;

type Run = fn(&Call) -> Option<Answer>;

const COMMANDS: &[(&str, Run)] = &[
    ("q", kit_q::entry::run),
    ("t", kit_t::run),
    ("cap", kit_cap::run),
    ("builds", kit_builds::run),
    ("code-graph", kit_graph::run),
    (SWEEP, kit_sweep::background::take),
];
/// What a Rust program that breaks off exits with.
const BROKEN: i32 = 101;

/// Any status but 200 says that nothing ran.
pub fn answer(kit_root: &str, name: &str, body: &str) -> Reply {
    let not_run = |status: u16, why: &str| Reply::new(status, json!({ "error": why }));
    let Some((_, run)) = COMMANDS.iter().find(|(known, _)| *known == name) else { return not_run(404, "no such command") };
    let call = match call_of(body, kit_root, Clock::system().now_ms) {
        Ok(call) if is_served(name, &call.args) => call,
        Ok(_) => return not_run(409, "this line needs a program of its own"),
        Err(why) => return not_run(400, &why),
    };
    let answered = panic::catch_unwind(AssertUnwindSafe(|| run(&call))).unwrap_or_else(|_| {
        let stderr = format!("{name}: the kit's service broke off while it ran this (a kit bug). A change may be done in part: look before you send it again.\n");
        Some(Answer { stderr, code: BROKEN, ..Answer::default() })
    });
    kit_graph::drop_unused(call.now_ms);
    Reply::new(200, told(answered.as_ref()))
}
