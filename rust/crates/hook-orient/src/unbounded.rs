//! A session with no store above its folder (hooks/orient-unbounded.mjs): the catch-all store is named, the session
//! id is kept where the CLIs read it, and a topic is asked for.

use hook_core::Answer;
use kit_base::jspath::{self, Style};
use kit_store::closure_scans::scan_inbox;
use kit_store::questions::bill_of_work::bill_of_work_lines;
use kit_store::session_identity::{read_identity, write_identity, Patch};
use kit_store::unbounded::unbounded_root;

use crate::notices::BILL_HEADER;
use crate::{rules, topics, Ctx};

const SESSION_SHORT: usize = 8;
const RULE_WIDTH: usize = 78;

pub fn orient(mut ctx: Ctx) -> Answer {
    let call = ctx.call;
    let Some(root) = unbounded_root(&call.env, &call.cwd) else { return Answer::pass() };
    let ai = jspath::join(Style::native(), &[&root, ".ai"]);
    let mut session = call.payload.session_id().to_string();
    if session.is_empty() {
        session = read_identity(&ai).session;
    }
    let id = write_identity(&ai, Patch { session: Some(&session), ..Patch::default() }, call.clock.now_ms);

    ctx.out.extend(crate::notices::composed::warning(call));
    rules(&mut ctx);
    ctx.out.push("=== UNBOUNDED SESSION — no .ai above this cwd; the catch-all store is in use ===".into());
    let short: String = id.session.chars().take(SESSION_SHORT).collect();
    let session = if short.is_empty() { String::new() } else { format!("   session: {short}") };
    ctx.out.push(format!("store: {ai}{session}"));
    ctx.out.push(if id.topic.is_empty() {
        "topic: NONE SET — run `cap topic <slug>` before capturing, or items land unlabelled".into()
    } else {
        format!("topic: {}   (change it any time: cap topic <slug>)", id.topic)
    });
    ctx.out.push(match scan_inbox(&call.env, &root, 0, call.clock.now_ms) {
        Ok(found) => format!("open captures: {}   [q inbox]", found.total),
        Err(why) => format!("open captures {why}"),
    });
    ctx.out.push(BILL_HEADER.into());
    ctx.out.extend(bill_of_work_lines());
    // The count of open captures has already said why a database did not answer.
    if let Ok(Some(line)) = topics::line(&ctx, &root) {
        ctx.out.push(line);
    }
    ctx.out.push("capture: cap \"…\"   ·   promote into a repo: t move <id> <repo-path>".into());
    ctx.out.push("=".repeat(RULE_WIDTH));
    let mut answer = Answer::pass().print(&format!("{}\n", ctx.out.join("\n")));
    for (check, error) in ctx.faults {
        answer = answer.fault(check, error);
    }
    answer
}
