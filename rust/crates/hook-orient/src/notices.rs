//! The top of the orientation (lib/orient/notices.mjs, rulings, red-by-design, brief-misses, screenshot-feedback):
//! the bill-of-work rule, the retrieval ritual and the machine-level warnings.

use hook_dispatch_rules::model_lineup::{capability_status, models_line};
use hook_reply_rules::question_audits::misses_since;
use kit_base::identity::resolve_user;
use kit_base::paths::{project_name, store_root};
use kit_store::agent_gate_guide::{cargo_call_line, conflict_and_size_line};
use kit_store::dispatch::framework_scope::consumes_framework;
use kit_store::dispatch::inbox_rulings::unpromoted_rulings;
use kit_store::dispatch::ruling_messages::orient_block;
use kit_store::questions::bill_of_work::bill_of_work_lines;
use kit_store::questions::red_by_design::{age_days, read_entries, STALE_DAYS};
use kit_store::questions::uat_day::orient_line;
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::dispatch_ladder::dispatch_drift;

use crate::budget::starts_block;
use crate::facts::broker;
use crate::{clip, Ctx};

mod screenshots;

const RED_SHOWN: usize = 8;
const MISS_WINDOW_DAYS: i64 = 7;
const MISS_SESSIONS_SHOWN: usize = 3;
const SESSION_ID_CHARS: usize = 8;

pub const BILL_HEADER: &str = "--- BILL OF WORK REQUIRED (KIT-D132) ---";

const RETRIEVAL: [&str; 6] = [
    "--- RETRIEVAL FIRST (before proposing/designing/claiming ANYTHING) ---",
    "  q fts <nouns>        already settled/filed? SEARCH before you design — relitigation is a process failure",
    "  q recent [Nd] [scope] what happened lately: decisions, fixed, moves, created (default 7d)",
    "  q open | trail <id> | governing <path> | doc-trail <id> | show <id>   (full surface: q --help)",
    "  q gates agent|plan|question|source   read first (KIT-D147); dry-run a brief or questionnaire (q gates agent|question --draft <file.json>) until PASS",
    "--- READ AND WRITE (one refused segment throws away the whole batched call) ---",
];

const SEARCH_GUIDE: [&str; 6] = [
    "  q code <text> [--lang rust] [--path crates/x] [--regex -i -w] [--multiline] [-C 2] [--kind code|doc|config|ticket] [-l] [--limit 0]",
    "  q sym <name> [--type fn,struct,impl,use,mod]   definitions, impls, uses, mod tree",
    "  q file <glob>                                   find files by path",
    "  q cannot do it? cap feature \"q: <gap>\" --project claude-kit (never grep silently)",
    "  Adoption ledger: <framework>/docs/CHOICES.toml — cite the row before naming any crate alternative: q code <crate> --dir <that file> -C 3, never sed -n or cat.",
    "  An empty/failed query is \"NOT CHECKED\", never \"does not exist\".",
];

/// hooks/lib/refused-habits.mjs, `HABITS`.
fn habits() -> [String; 4] {
    [
        "  one file or a line range: the Read tool, never cat/sed/head/tail/grep, saved logs too (search one: q code <text> --dir <file>). A .ai/ item: q show <id> [<id> ...]".into(),
        "  a new file you author, drafts included: the Write tool, never a heredoc or redirect; edits: the Edit tool".into(),
        "  changing a .ai item: t notes <id> \"<prose>\" appends, t edit <id> --section <name> --file <draft> replaces, never Edit or Write".into(),
        "  a command naming the machine registry runs no script: read it with the Read tool, no heredoc beside its path (a script is a Write tool file)".into(),
    ]
}

pub fn header(ctx: &mut Ctx) {
    ctx.out.push("=== PROJECT ORIENTATION (on-disk record — trust over any summary or your memory) ===".into());
    ctx.out.push(format!("Repo: {}", ctx.root));
    ctx.out.push(String::new());
    ctx.out.push(BILL_HEADER.into());
    ctx.out.extend(bill_of_work_lines());
    ctx.out.push(String::new());
    ctx.out.extend(RETRIEVAL.map(String::from));
    ctx.out.extend(habits());
    ctx.out.push("--- SEARCH WITH q, NOT grep/rg: a folder or tree is q code <text> --path <dir>, never the Grep tool ---".into());
    ctx.out.extend(SEARCH_GUIDE.map(String::from));
    ctx.out.push(String::new());
}

pub fn uat(ctx: &mut Ctx) {
    let root = handoff_root(ctx);
    let line = orient_line(&tree_changes::turns_of(ctx.call), &root, ctx.call.clock.now_ms);
    if !line.is_empty() {
        ctx.out.push(if starts_block(&line) { line } else { format!("--- {line}") });
    }
}

/// `uatRoot()` read from folders: the project the session started in, else the outermost superproject.
fn handoff_root(ctx: &Ctx) -> String {
    let started = ctx.call.env.non_empty("CLAUDE_PROJECT_DIR").and_then(|dir| store_root(dir));
    if let Some(root) = started {
        return root;
    }
    let mut top = ctx.root.clone();
    // A submodule's `.git` is a file that names a folder under the superproject's `modules`.
    while std::fs::read_to_string(format!("{top}/.git")).is_ok_and(|link| link.replace('\\', "/").contains("/modules/")) {
        let above = std::path::Path::new(&top).ancestors().skip(1).find(|dir| dir.join(".git").exists());
        let Some(above) = above else { break };
        top = above.to_string_lossy().into_owned();
    }
    if store_root(&top).as_deref() == Some(top.as_str()) {
        top
    } else {
        ctx.root.clone()
    }
}

fn accepted_forms(ctx: &mut Ctx) {
    ctx.out.push("--- ACCEPTED FORMS (what a gate asks for) ---".into());
    ctx.out.push(conflict_and_size_line());
    if std::path::Path::new(&ctx.root).join("Cargo.toml").exists() {
        let writer = kit_store::tool_writes::writer_id(ctx.call.payload.session_id(), "");
        let kit = ctx.call.kit_root.clone();
        let line = cargo_call_line(&writer, &|tool, _| format!("node \"{kit}/scripts/{tool}.mjs\""));
        if !line.is_empty() {
            ctx.out.push(line);
        }
    }
    ctx.out.push(String::new());
}

pub fn warnings(ctx: &mut Ctx) {
    accepted_forms(ctx);
    let (kit_root, root, now) = (&ctx.call.kit_root, ctx.root.clone(), ctx.call.clock.now_ms);
    if consumes_framework(&root, kit_root) || screenshots::has_intake(&root) {
        ctx.out.extend(screenshots::lines(&root));
    }
    let broker = broker(ctx);
    if let Some((found, checked)) = &broker {
        ctx.out.extend(found.health.iter().map(|w| format!("!! {w} ({checked})")));
    }
    let (env, kit_root) = (&ctx.call.env, &ctx.call.kit_root);
    if let Some(drift) = dispatch_drift(&root, kit_root, &ctx.call.cwd) {
        ctx.out.push(format!("!! {drift}"));
    }
    if let Ok(status) = capability_status(env, kit_root, now) {
        let line = models_line(&status, env, kit_root);
        ctx.out.push(if starts_block(&line) { line } else { format!("--- {line}") });
    }
    ctx.out.extend(broker.into_iter().flat_map(|(found, _)| found.no_daemon));
}

pub fn rulings(ctx: &mut Ctx) {
    let env = &ctx.call.env;
    let registry = read_registry(&registry_path(env));
    let user = resolve_user(env, registry.user.as_str());
    match unpromoted_rulings(env, &ctx.root, ctx.call.clock.now_ms, &user) {
        Ok(found) => ctx.out.extend(orient_block(&found)),
        Err(why) => ctx.out.push(format!("!! rulings in the inbox {why}")),
    }
}

pub fn red_by_design(ctx: &mut Ctx) {
    let now = ctx.call.clock.now_ms;
    let mut old: Vec<_> = read_entries(&ctx.root)
        .into_iter()
        .filter_map(|entry| age_days(&entry, now).filter(|age| *age > STALE_DAYS).map(|age| (age, entry)))
        .collect();
    if old.is_empty() {
        return;
    }
    old.sort_by_key(|(age, _)| std::cmp::Reverse(*age));
    ctx.out.push(format!(
        "--- RED BY DESIGN, OVER {STALE_DAYS} DAYS (named-debt tests the red-test gate exempts; raise each to the maintainer: sign the fix or keep it red) ---"
    ));
    ctx.out.extend(old.iter().take(RED_SHOWN).map(|(age, e)| format!("  {} ({age}d) {}; fix: {}", e.test, e.decided_by.join(", "), e.owner)));
    if old.len() > RED_SHOWN {
        ctx.out.push(format!("  +{} more", old.len() - RED_SHOWN));
    }
    ctx.out.push("  Only the maintainer renews or clears one. He keeps it red: t red-by-design add <test> --decided-by <id> --reason \"<why>\" (renews the date). Fixed or ruled green: t red-by-design remove <test>.".into());
    ctx.out.push(String::new());
}

pub fn brief_misses(ctx: &mut Ctx) {
    let misses = misses_since(&ctx.call.env, &project_name(&ctx.root), MISS_WINDOW_DAYS, ctx.call.clock.now_ms);
    if misses.is_empty() {
        return;
    }
    let total: u64 = misses.iter().map(|m| m.count as u64).sum();
    let by_session: Vec<String> = misses
        .iter()
        .take(MISS_SESSIONS_SHOWN)
        .map(|m| {
            let short = clip(&m.session, SESSION_ID_CHARS + 1).replace('…', "");
            format!("{} x{}", if short.is_empty() { "unknown" } else { &short }, m.count)
        })
        .collect();
    ctx.out.push(String::new());
    ctx.out.push(format!(
        "!! THIN QUESTIONNAIRE SUMMARIES ({total} in {MISS_WINDOW_DAYS} days): {}. Write a plain summary before every questionnaire (KIT-D153).",
        by_session.join(", ")
    ));
}
