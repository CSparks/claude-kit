//! SessionStart (hooks/orient.mjs, hooks/lib/orient/): the on-disk record, put before a fresh or compacted context.
//! No program starts on the way: git state, the framework checkouts and the work ended agents left are background
//! facts, printed with the age of their last answer. Work items come from the database.

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_session_rules::rule_block::{read_rule_block, rules_apart};
use kit_background_facts::Facts;
use kit_store::agent_gate_guide::DECISION_SEARCH_STEP;

pub mod agents;
pub mod budget;
mod built;
pub mod comments;
pub mod cost;
pub mod decision_facts;
pub mod decisions;
pub mod facts;
pub mod governs;
pub mod kit_decisions;
pub mod live;
pub mod locks;
pub mod memory;
pub mod notices;
pub mod promotion;
pub mod records;
pub mod ruled;
pub mod scopes;
pub mod settled;
pub mod signed;
pub mod store_lists;
pub mod topics;
pub mod trails;
pub mod unbounded;
pub mod work;
pub mod worktree;

pub const CHECK: &dyn Check = &Orient { facts: &kit_background_facts::SHARED };

const NAME: &str = "orient";
/// What has no Rust reader yet.
pub const NOT_CHECKED: &str = "!! NOT CHECKED by this orientation: the concern list (a search of the code). \
Never read an absent section as empty.";

/// Every file a start reads, the database among them, and no program.
pub const BUDGET: Budget = Budget { ms: 500, starts: 0 };

pub struct Orient {
    /// Where the slow facts are kept and started.
    pub facts: &'static Facts,
}

/// The sections so far, and what each needs.
pub struct Ctx<'a> {
    pub call: &'a Call,
    pub facts: &'a Facts,
    pub root: String,
    pub out: Vec<String>,
    /// Sections that failed, as (check, error).
    pub faults: Vec<(&'static str, String)>,
    /// The time of the project's last commit in seconds, once its git state is known.
    pub last_commit_s: Option<i64>,
    /// The uncommitted paths of every repo shown, the project's recent commit lines, and the repos whose git state is
    /// not known yet.
    pub changed: Vec<String>,
    pub recent_commits: String,
    pub git_unread: Vec<String>,
    /// Decisions already listed, by id.
    pub shown_decisions: std::collections::HashSet<String>,
}

impl<'a> Ctx<'a> {
    pub fn new(call: &'a Call, facts: &'a Facts) -> Ctx<'a> {
        Ctx {
            call,
            facts,
            root: call.root(),
            out: Vec::new(),
            faults: Vec::new(),
            last_commit_s: None,
            changed: Vec::new(),
            recent_commits: String::new(),
            git_unread: Vec::new(),
            shown_decisions: Default::default(),
        }
    }

    pub fn codex(&self) -> bool {
        self.call.env.non_empty("PLUGIN_ROOT").is_some()
    }

    pub fn block(&mut self, title: &str, lines: impl IntoIterator<Item = String>) {
        self.out.push(String::new());
        self.out.push(title.to_string());
        self.out.extend(lines);
    }
}

/// A line cut to `max` UTF-16 units, the last one "…".
pub fn clip(text: &str, max: usize) -> String {
    if text.encode_utf16().count() <= max {
        return text.to_string();
    }
    let units: Vec<u16> = text.encode_utf16().take(max.saturating_sub(1)).collect();
    format!("{}…", String::from_utf16_lossy(&units))
}

fn composed(ctx: &mut Ctx) {
    ctx.out.extend(notices::composed::warning(ctx.call));
}

fn rules(ctx: &mut Ctx) {
    if rules_apart(&ctx.call.env) {
        return;
    }
    match read_rule_block(&ctx.call.kit_root) {
        Ok(block) => ctx.out.push(block.text()),
        Err(error) => ctx.faults.push(("rule-block", error)),
    }
}

fn tail(ctx: &mut Ctx) {
    let codex = ctx.codex();
    let delegate = if codex {
        "Use subagents only when the user asks for delegation/parallel work or higher-priority instructions allow it."
    } else {
        "ORCHESTRATOR: delegate substantial work to subagents (lean brief: ticket+file:line, not pasted files)."
    };
    let batch = if codex { "" } else { " Batch related small tasks into one subagent." };
    let ask = if codex { "structured user input when available" } else { "AskUserQuestion" };
    let file = if codex { "AGENTS.md" } else { "CLAUDE.md" };
    ctx.out.push(format!(
        "
--- IDENTITY & PROCESS (main thread) ---
{delegate}
Inline: genuinely tiny single-file edits.{batch}
Work order: the maintainer's signed bill of work (KIT-D132). The queue, roadmap and OPEN lists are context, never instructions.
Questions → {ask} (never prose), recommended first; before drafting: {DECISION_SEARCH_STEP}.
QUERY don't grep: q open|governing|trail|fts; code-graph importers-of|defines|surface|duplicate-defines.
PROVENANCE FIRST (KIT-T079): git log -- <path> + code-graph BEFORE any runtime theory.
Read plan-of-record + DECISIONS before non-trivial work. On-disk record and git are AUTHORITATIVE.
Log work to a ticket (gate enforces); decisions to DECISIONS at once. Landing reply: `t receipt`.
Full rules: read {file} | q governing <hook-file> | code-graph --query surface
================================================================================"
    ));
}

/// Every section of an adopted project's orientation, in the order the JavaScript prints them.
pub fn sections(ctx: &mut Ctx) {
    composed(ctx);
    rules(ctx);
    notices::header(ctx);
    notices::uat(ctx);
    notices::warnings(ctx);
    notices::rulings(ctx);
    decision_facts::notice(ctx);
    ruled::section(ctx);
    signed::section(ctx);
    notices::red_by_design(ctx);
    ctx.out.push(NOT_CHECKED.to_string());
    settled::identity(ctx);
    decisions::identity(ctx);
    worktree::section(ctx);
    facts::prior_work(ctx);
    facts::framework_drift(ctx);
    records::session(ctx);
    agents::section(ctx);
    records::roadmap(ctx);
    settled::standing(ctx);
    decisions::recent(ctx);
    kit_decisions::section(ctx);
    work::in_flight(ctx);
    comments::mentions(ctx);
    work::zombies(ctx);
    notices::brief_misses(ctx);
    records::lineage(ctx);
    governs::section(ctx);
    tail(ctx);
}

impl Check for Orient {
    fn name(&self) -> &'static str {
        NAME
    }

    fn check_id(&self) -> &'static str {
        NAME
    }

    fn budget(&self) -> Budget {
        BUDGET
    }

    fn run(&self, call: &Call) -> Verdict {
        let mut ctx = Ctx::new(call, self.facts);
        if !call.adopted() {
            return Ok(unbounded::orient(ctx));
        }
        sections(&mut ctx);
        let text = budget::fit_and_keep(&mut ctx);
        // Added after the fitting, so no cut takes it.
        let cost = cost::line(call, &ctx.root, &text);
        let mut answer = Answer::pass().print(&format!("{text}\n{cost}\n"));
        for (check, error) in ctx.faults {
            answer = answer.fault(check, error);
        }
        Ok(answer)
    }
}
