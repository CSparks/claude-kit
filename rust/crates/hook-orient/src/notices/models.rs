//! The model lines (scripts/dispatch-ladder.mjs, model-lineup.mjs, coordination-model.mjs, dispatch-report.mjs): a
//! project's own dispatch block, the capability table's age, the main thread's model and the open proposals to
//! change the table.

use std::collections::HashSet;

use hook_dispatch_rules::model_lineup::{capability_status, models_line};
use kit_background_facts::{Kind, Run};
use kit_base::file_memo::shared_text;
use kit_base::jspath::{self, Style};
use kit_store::tickets::dispatch_ladder::{dispatch_drift, ladder_root, read_ladder, Ladder};
use kit_store::tickets::kit_bugs::kit_store_root;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::budget::starts_block;
use crate::facts::pending;
use crate::{later, Ctx};

const TITLE: &str = "MODEL TABLE";
const MODELS: Kind = Kind { name: "orient-models", stale_after_ms: 5 * 60_000, limit_ms: 30_000 };
const FAMILIES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
const RANKED: [&str; 5] = ["local-qwen", "haiku", "sonnet", "opus", "fable"];
const OUTCOMES_REL: &str = ".ai/dispatch-outcomes.jsonl";
const MIN_LANDINGS: u32 = 3;
const FLAG_RUNS: u32 = 2;
const PROPOSALS_SHOWN: usize = 3;
const DATE_CHARS: usize = 10;

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The model family the table gives the main thread, and those it gives a plan.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Coordination {
    row: String,
    planners: String,
}

impl Coordination {
    fn of(ladder: &Ladder) -> Option<Coordination> {
        let row = text(ladder.jobs.get("coordination")?, "family").to_string();
        let plan = ladder.jobs.get("plan");
        let planners: Vec<&str> = ["family", "fallback"].iter().filter_map(|k| plan.map(|p| text(p, k))).filter(|f| !f.is_empty()).collect();
        let planners = if planners.is_empty() { "opus".to_string() } else { planners.join(", fallback ") };
        Some(Coordination { row, planners })
    }
}

/// The warning when the main thread runs another family than the table's coordination row names.
fn main_thread(model: &str, Coordination { row, planners }: &Coordination) -> Option<String> {
    let lower = model.to_lowercase();
    let family = FAMILIES.iter().find(|f| lower.contains(*f))?;
    (row != family).then(|| format!(
        "!! main thread runs {family} ({model}); coordination runs on {row} (KIT-D098): switch with `/model {row}`. Planning is a dispatch to the plan job ({planners}), never this thread's work."
    ))
}

/// The dearness of a family, when the table ranks it.
fn rank(family: &str) -> Option<usize> {
    RANKED.iter().position(|known| *known == family)
}

/// The open proposals of one job's outcomes newer than its evidence date, in the order the models first appear.
fn proposals_of(job: &str, row: &Value, outcomes: &[Value]) -> Vec<String> {
    let row_family = text(row, "family");
    let Some(row_rank) = rank(row_family) else { return Vec::new() };
    if row.get("explicit_only").is_some_and(|v| v == &Value::Bool(true) || v.as_str().is_some_and(|s| !s.is_empty())) {
        return Vec::new();
    }
    let evidence = text(row, "evidence");
    let mut models: Vec<(&str, u32, u32)> = Vec::new();
    for outcome in outcomes.iter().filter(|o| text(o, "job") == job) {
        let date: String = text(outcome, "ts").chars().take(DATE_CHARS).collect();
        if !evidence.is_empty() && date.as_str() <= evidence {
            continue;
        }
        let model = match text(outcome, "model") {
            "" => "unknown",
            model => model,
        };
        let at = models.iter().position(|m| m.0 == model).unwrap_or_else(|| {
            models.push((model, 0, 0));
            models.len() - 1
        });
        if text(outcome, "outcome") == "failed" {
            models[at].2 += 1;
        } else {
            models[at].1 += 1;
        }
    }
    let mut out = Vec::new();
    for (model, landings, failures) in models {
        let Some(at) = rank(model) else { continue };
        if at < row_rank && at >= 1 && landings >= MIN_LANDINGS && failures == 0 {
            out.push(format!("{job}: {row_family}->{model} ({landings} landed clean)"));
        } else if at > row_rank && landings + failures >= FLAG_RUNS {
            out.push(format!("{job}: {model} on {row_family} row x{}", landings + failures));
        }
    }
    out
}

/// The `!! dispatch:` line over the outcome ledgers of these projects.
fn dispatch_line(run: &Run, roots: &[String], ladder: &Ladder) -> Option<String> {
    let mut seen = HashSet::new();
    let mut outcomes: Vec<Value> = Vec::new();
    for root in roots {
        let root = jspath::resolve(Style::native(), &run.repo, &[root]);
        if !seen.insert(root.clone()) {
            continue;
        }
        let file = jspath::join(Style::native(), &[&root, OUTCOMES_REL]);
        let Some(ledger) = shared_text(&file, &run.env) else { continue };
        outcomes.extend(ledger.split('\n').filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    }
    if outcomes.is_empty() {
        return None;
    }
    let open: Vec<String> = ladder.jobs.iter().flat_map(|(job, row)| proposals_of(job, row, &outcomes)).collect();
    if open.is_empty() {
        return None;
    }
    let shown = open.iter().take(PROPOSALS_SHOWN).map(String::as_str).collect::<Vec<_>>().join("; ");
    let more = if open.len() > PROPOSALS_SHOWN { "; ..." } else { "" };
    Some(format!("!! dispatch: {} open proposal(s) — {shown}{more} — node scripts/dispatch-report.mjs", open.len()))
}

/// What the capability table and the ledgers say, whichever model asks. Empty when the table cannot be read.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Table {
    status: Option<String>,
    coordination: Option<Coordination>,
    proposals: Option<String>,
}

/// The kit's table is asked of git and the ledgers are read, so this runs off the start's path.
fn read_table(run: &Run, kit_root: &str) -> Table {
    let Ok(status) = capability_status(&run.env, kit_root, run.now_ms) else { return Table::default() };
    let status = Some(models_line(&status, &run.env, kit_root));
    let Ok(ladder) = read_ladder(kit_root, ladder_root(&run.env, kit_root), &run.env) else { return Table { status, ..Table::default() } };
    let roots: Vec<String> = std::iter::once(run.repo.clone()).chain(kit_store_root(&run.env)).collect();
    Table { status, coordination: Coordination::of(&ladder), proposals: dispatch_line(run, &roots, &ladder) }
}

/// The lines for a session that runs `model`, empty when the project does not ask about its main thread.
fn said(table: Table, model: &str, checked: &str) -> Vec<String> {
    let status = table.status.map(|line| if starts_block(&line) { format!("{line}{checked}") } else { format!("--- {line}{checked}") });
    let main_thread = table.coordination.and_then(|row| main_thread(model, &row));
    [status, main_thread, table.proposals].into_iter().flatten().collect()
}

pub fn section(ctx: &mut Ctx) {
    let call = ctx.call;
    ctx.out.extend(dispatch_drift(&ctx.root, &call.kit_root, &call.cwd).map(|drift| format!("!! {drift}")));
    let asked = !call.excluded("coordination-model", &ctx.root);
    let model = if asked { call.payload.text("model").to_string() } else { String::new() };
    let (kit_root, now) = (call.kit_root.clone(), call.clock.now_ms);
    let known = ctx.facts.ask(&MODELS, &ctx.root, &call.env, now, move |run| serde_json::to_string(&read_table(run, &kit_root)).ok());
    let of = model.clone();
    later::follow(ctx, &MODELS, &ctx.root, known.as_ref(), move |told: Option<Table>, now| {
        later::new_lines(TITLE, told.map(|table| said(table, &of, "")), said(now, &of, ""))
    });
    let table = known.and_then(|known| Some((serde_json::from_str(&known.value).ok()?, known.checked(now))));
    match table {
        None => ctx.out.push(pending(TITLE)),
        Some((table, checked)) => ctx.out.extend(said(table, &model, &format!(" ({checked})"))),
    }
}
