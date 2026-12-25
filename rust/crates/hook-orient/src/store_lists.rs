//! Two lists out of the store: open kit tickets (scripts/kit-bug.mjs), read off the start's path because the shared
//! lookup opens each ticket's file, and directive decisions with no test (hooks/lib/directive.mjs).

use std::fs;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_background_facts::{Kind, Run};
use kit_store::cache::{fronts, project_items, Front, Query, Wanted};
use kit_store::tickets::frontmatter::frontmatter_block;
use kit_store::tickets::kit_bugs::{kit_store_root, open_bugs_among};

use crate::facts::{lines_of, pending};
use crate::decision_facts::scope;
use crate::{clip, Ctx};

const KIT_BUGS: Kind = Kind { name: "orient-kit-bugs", stale_after_ms: 60_000, limit_ms: 30_000 };
const BUGS_SHOWN: usize = 8;
const BUG_TITLE_MAX: usize = 120;
const DIRECTIVES_SHOWN: usize = 5;
const DIRECTIVE_TITLE_MAX: usize = 80;
const CLOSED: [&str; 3] = ["review", "done", "superseded"];
const STANDING_KIT_AGENT: &str = "Policy (KIT-D094, KIT-D145): ticket every kit misbehaviour at once and dispatch its fix the same turn, bill or no bill; ONE standing kit agent (writer in the claude-kit checkout, reused warm) takes them. No inline kit diagnosis by the orchestrator.";

fn bug_block(run: &Run, now: i64) -> Option<Vec<String>> {
    let Some(root) = kit_store_root(&run.env) else { return Some(Vec::new()) };
    let found = project_items(&run.env, &root, Query { stores: &["tickets"], ..Query::default() }).ok()?;
    let open: Vec<&str> = found.iter().filter(|(item, _)| !CLOSED.contains(&item.status.as_str())).map(|(item, _)| item.id.as_str()).collect();
    let bugs = open_bugs_among(&run.env, now, &open).ok()?;
    if bugs.is_empty() {
        return Some(Vec::new());
    }
    let shown = bugs.len().min(BUGS_SHOWN);
    let mut lines = vec![
        format!("--- OPEN kit tickets, dispatch a fix agent for each now (KIT-D145): open kit-bug / kit-feature tickets, {} open, showing {shown} (never a workaround) ---", bugs.len()),
        format!("  {STANDING_KIT_AGENT}"),
    ];
    lines.extend(bugs.iter().take(BUGS_SHOWN).map(|b| {
        let priority = if b.priority.is_empty() { String::new() } else { format!(" [{}]", b.priority) };
        format!("  {}{priority} — {}", b.id, clip(&b.title, BUG_TITLE_MAX))
    }));
    lines.push(String::new());
    Some(lines)
}

pub fn kit_bugs(ctx: &mut Ctx) {
    let now = ctx.call.clock.now_ms;
    match lines_of(ctx, &KIT_BUGS, "", move |run| bug_block(run, now)) {
        None => ctx.out.push(pending("OPEN kit tickets")),
        Some((lines, _)) => ctx.out.extend(lines),
    }
}

/// The test paths of a directive: the inline list the database holds, else the block list only its file has.
fn enforced_by(root: &str, decision: &Front) -> Vec<String> {
    let inline = decision.list("enforced_by");
    if !inline.is_empty() || decision.given("enforced_by").is_none() {
        return inline;
    }
    let file = jspath::join(Style::native(), &[root, ".ai", &decision.file]);
    fs::read(file).map_or(inline, |bytes| block_list(frontmatter_block(&String::from_utf8_lossy(&bytes)), "enforced_by"))
}

/// The `- item` lines under `key:`.
fn block_list(frontmatter: &str, key: &str) -> Vec<String> {
    let under = frontmatter.lines().skip_while(|line| line.strip_prefix(key).is_none_or(|rest| !rest.starts_with(':'))).skip(1);
    under
        .map_while(|line| line.starts_with(char::is_whitespace).then(|| line.trim().strip_prefix('-')).flatten())
        .map(|item| item.trim().trim_matches(['"', '\'']).to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

/// Why a directive decision is not held by a test; `None` when it is, or is no directive.
pub fn directive_problem(root: &str, decision: &Front) -> Option<String> {
    let directive = decision.field("directive").trim_matches(['"', '\'']).to_lowercase();
    if directive != "true" && directive != "yes" {
        return None;
    }
    let paths = enforced_by(root, decision);
    if paths.is_empty() {
        return Some("a directive decision needs `enforced_by: <test paths>` naming the tests that keep it true".to_string());
    }
    let missing: Vec<&str> =
        paths.iter().map(String::as_str).filter(|p| !Path::new(&jspath::join(Style::native(), &[root, p])).exists()).collect();
    (!missing.is_empty()).then(|| format!("enforced_by names tests that do not exist: {}", missing.join(", ")))
}

pub fn directives(ctx: &mut Ctx) {
    let scope = scope(&ctx.root);
    let wanted = Wanted { stores: &["decisions"], keys: &["directive"], in_force: false };
    // The open-work block has already said why the database did not answer.
    let Ok(found) = fronts(&ctx.call.env, &scope, &wanted) else { return };
    let unread = found.iter().filter(|d| d.fields.is_none()).count();
    let mut rows: Vec<String> = found
        .iter()
        .filter_map(|d| Some(format!("  {} — {} — {}", d.id, clip(&d.title, DIRECTIVE_TITLE_MAX), directive_problem(&ctx.root, d)?)))
        .take(DIRECTIVES_SHOWN)
        .collect();
    if unread > 0 {
        rows.push(format!("  {unread} decision(s) not checked: the database has not read their frontmatter yet"));
    }
    if rows.is_empty() {
        return;
    }
    ctx.out.push("--- DIRECTIVES WITHOUT A TEST (a directive stays true only while a test enforces it) ---".to_string());
    ctx.out.extend(rows);
    ctx.out.push(String::new());
}
