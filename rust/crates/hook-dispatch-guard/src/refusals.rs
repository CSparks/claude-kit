//! Every refusal of a dispatch, in the order the JavaScript lists them.

use hook_dispatch_rules::capability_stale::{stale_block, STALE_TABLE_CHECK};
use hook_dispatch_rules::dispatch_difficulty::{difficulty_check, DIFFICULTY_CHECK};
use hook_dispatch_rules::gate_protocol::COLD_BUILD_CHECK;
use hook_dispatch_rules::{
    dispatch_background_run as background, dispatch_brief as brief, dispatch_conformance as conformance, dispatch_decisions as decisions,
    dispatch_escalation as escalation, dispatch_fixed_look as fixed_look, dispatch_framework as framework, dispatch_lessons as lessons, dispatch_path_restore as restore,
    dispatch_prior_work as prior, dispatch_readonly_orders as orders, dispatch_rulings as rulings, dispatch_seeds as seeds,
    dispatch_tests as tests, dispatch_tree_project as tree_project, dispatch_ui as ui,
};
use hook_session_rules::prior_work::{prior_work, prior_work_lines, Query};
use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::red_run::ticket_notes;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::dispatch::agent_context::HandoffSources;
use kit_store::dispatch::dispatch_context::{handoff_block, tickets_cited, HandoffQuery, HANDOFF_CHECK};
use kit_store::dispatch::dispatch_job::{job_block, JobQuery};
use kit_store::frameworks::cap_routing::{project_table, Project};
use kit_store::frameworks::dispatch_readonly::{declared_read_only, owns_work};
use kit_store::questions::dispatch_target::is_openable;
use kit_store::registry::{read_registry, registry_path};
use kit_store::tickets::agent_roster::{read_agents, AGENT_ROSTER_TAIL};
use kit_store::tickets::gate_tokens::MAINTAINER_WORKTREE;
use serde_json::json;

use crate::facts::{Facts, Report};
use crate::model_checks::{ladder_block, unlabelled_block};
use crate::shared_tree::shared_tree_block;
use crate::text::pattern;
use crate::trees;

const JOB_CHECK: &str = "dispatch-job";
const PRIOR_LINES: usize = 8;

pub(crate) fn transcript<'a>(facts: &Facts<'a>) -> &'a str {
    facts.call.payload.text("transcript_path")
}

/// Judges nothing for a payload without a `tool_input` or a repo that excludes the check.
pub(crate) fn open(facts: &Facts, check: &str) -> bool {
    facts.has_input && !facts.excluded(check)
}

fn job_check(facts: &Facts, report: &mut Report) -> Option<String> {
    if !open(facts, JOB_CHECK) {
        return None;
    }
    let footer = facts.footer(JOB_CHECK);
    let definitions = facts.dispatch.definitions();
    let query = JobQuery { definitions: &definitions, root: facts.root, input: facts.input, prompt: facts.prompt, footer: &footer };
    report.read(JOB_CHECK, job_block(&query))
}

fn difficulty_gate(facts: &Facts, report: &mut Report) -> Option<String> {
    if !open(facts, DIFFICULTY_CHECK) {
        return None;
    }
    match difficulty_check(&facts.dispatch, transcript(facts), &facts.footer(DIFFICULTY_CHECK), facts.call.clock.now_ms) {
        Ok(verdict) => {
            if !verdict.warn.is_empty() {
                report.note(&verdict.warn);
            }
            Some(verdict.block).filter(|block| !block.is_empty())
        }
        Err(error) => {
            report.fault(DIFFICULTY_CHECK, error);
            None
        }
    }
}

fn escalation_check(facts: &Facts, report: &mut Report) -> Option<String> {
    let check = escalation::ESCALATION_CHECK;
    if !open(facts, check) {
        return None;
    }
    match escalation::escalation_block(&facts.dispatch, facts.read_only(), &facts.footer(check)) {
        Ok(asked) => report.asked(asked),
        Err(error) => {
            report.fault(check, error);
            None
        }
    }
}

fn stale_table_block(facts: &Facts, report: &mut Report) -> Option<String> {
    if !open(facts, STALE_TABLE_CHECK) {
        return None;
    }
    report.read(STALE_TABLE_CHECK, stale_block(&facts.dispatch, &facts.footer(STALE_TABLE_CHECK), facts.call.clock))
}

/// The paths of this machine a brief names. One of another host is left out before any file call: asking it can hang the
/// call and hand out the login.
fn named_paths(prompt: &str) -> Vec<String> {
    let found = pattern!(r#"(?:[A-Za-z]:[\\/]|/)[^{S}"'`)\],;]+"#).find_iter(prompt);
    let bare = found.map(|found| pattern!(r#"[.,;:!?)\]}"'`]+$"#).replace(found.as_str(), "").into_owned());
    bare.filter(|path| is_openable(path)).collect()
}

/// Does the brief name a checkout that is a git worktree? Its `.git` is a file pointing into `.git/worktrees/`; a
/// submodule's points into `.git/modules/`.
fn names_worktree(facts: &Facts) -> bool {
    for named in named_paths(facts.prompt) {
        let marker = jspath::join(Style::native(), &[&named, ".git"]);
        // A path in the prompt may be rooted at `/` alone.
        let marker = jspath::resolve(Style::native(), &facts.call.cwd, &[&marker]);
        if !local_files::is_file(&marker) {
            continue;
        }
        let Ok(bytes) = local_files::read(&marker) else { return true };
        if pattern!(r"(?i)gitdir:.*[\\/]worktrees[\\/]").is_match(&String::from_utf8_lossy(&bytes)) {
            return true;
        }
    }
    false
}

fn cold_worktree_block(facts: &Facts) -> Option<String> {
    if !facts.isolated() && !names_worktree(facts) {
        return None;
    }
    if MAINTAINER_WORKTREE.is_in(facts.prompt) || facts.excluded(COLD_BUILD_CHECK) {
        return None;
    }
    Some(
        [
            "BLOCKED: worktree / separate-checkout dispatch (KIT-D039, KIT-D074).".to_string(),
            format!("  agent: {}   root: {}", facts.label, facts.root),
            String::new(),
            "Every project uses ONE checkout on main: no worktrees, clones, feature branches or second".to_string(),
            "work directories. Separate copies duplicate effort, strand work, and in Rust each pays a".to_string(),
            "cold build (2026-08-04: 30+ min silent; 2026-09-28: an agent moved half-done work into".to_string(),
            "D:/dev/stiletto-d2 and force-deleted it).".to_string(),
            String::new(),
            "Fix: drop isolation:\"worktree\" and run in the main checkout (writers share it by declaring".to_string(),
            "[paths:]); keep the tree building by testing each step. Only if the maintainer explicitly asked for".to_string(),
            "a worktree: include [maintainer-asked-worktree: <his words>] in the prompt.".to_string(),
            String::new(),
            facts.footer(COLD_BUILD_CHECK),
        ]
        .join("\n"),
    )
}

fn projects(facts: &Facts) -> Vec<Project> {
    if tickets_cited(facts.prompt).is_empty() {
        return Vec::new();
    }
    project_table(&read_registry(&registry_path(&facts.call.env)))
}

fn prior_work_check(facts: &Facts) -> Option<String> {
    let check = prior::PRIOR_WORK_CHECK;
    if !open(facts, check) {
        return None;
    }
    let env = &facts.call.env;
    let lines = |tree: &str, paths: Option<&[String]>| {
        let query = Query { paths: paths.unwrap_or(&[]), min_age_ms: 0.0, now_ms: facts.call.clock.now_ms };
        let found = prior_work(tree, &query, env);
        if found.untracked.is_empty() && found.stashes.is_empty() {
            Vec::new()
        } else {
            prior_work_lines(&found, PRIOR_LINES)
        }
    };
    prior::prior_work_block(&facts.dispatch, &lines, &facts.footer(check))
}

fn rulings_check(facts: &Facts, report: &mut Report) -> Option<String> {
    let check = rulings::RULINGS_CHECK;
    if !open(facts, check) {
        return None;
    }
    let env = &facts.call.env;
    let user = resolve_user(env, read_registry(&registry_path(env)).user.as_str());
    report.asked(rulings::rulings_block(&facts.dispatch, &facts.footer(check), facts.call.clock.now_ms, &user))
}

fn decisions_check(facts: &Facts, report: &mut Report) -> Option<String> {
    let check = decisions::DECISIONS_CHECK;
    if !open(facts, check) {
        return None;
    }
    report.asked(decisions::decisions_block(&facts.dispatch, &facts.footer(check)))
}

/// Only a dispatch that owns ticket work takes a writer over.
fn handoff_check(facts: &Facts) -> Option<String> {
    if !open(facts, HANDOFF_CHECK) {
        return None;
    }
    let definitions = facts.dispatch.definitions();
    let replacing = json!({ "scope": facts.label, "readOnly": declared_read_only(facts.prompt) });
    if !owns_work(&definitions, facts.root, &replacing) || tickets_cited(facts.prompt).is_empty() {
        return None;
    }
    let env = &facts.call.env;
    let rows = read_agents(facts.root, AGENT_ROSTER_TAIL, None);
    let table = projects(facts);
    let collapse = |lines: &[&str]| collapse_repeats(lines, MIN_RUN);
    let notes = |root: &str, ticket: &str| ticket_notes(env, root, ticket).ok().flatten();
    let sources = HandoffSources { table: &table, definitions: &definitions, collapse: &collapse, notes: &notes };
    handoff_block(&HandoffQuery { root: facts.root, prompt: facts.prompt, footer: &facts.footer(HANDOFF_CHECK), rows: &rows, sources })
}

/// The refusals of the call.
pub(crate) fn all(facts: &Facts, report: &mut Report) -> Vec<String> {
    let dispatch = &facts.dispatch;
    let prompt = facts.prompt;
    // A check that needs only the brief and its footer.
    let gated = |check: &'static str, judge: &dyn Fn(&str) -> Option<String>| open(facts, check).then(|| judge(&facts.footer(check))).flatten();
    // The parts timed by name are the ones that read more than the brief; hook-service --times shows them.
    let env = &facts.call.env;
    let blocks = [
        ladder_block(facts),
        unlabelled_block(facts),
        job_check(facts, report),
        difficulty_gate(facts, report),
        escalation_check(facts, report),
        stale_table_block(facts, report),
        cold_worktree_block(facts),
        env.timed("roster", || shared_tree_block(facts)),
        gated(tree_project::TREE_PROJECT_CHECK, &|footer| tree_project::tree_project_block(dispatch, facts.read_only(), footer)),
        trees::holder_check(facts, report),
        trees::broker_owned_check(facts),
        trees::worker_check(facts),
        gated(lessons::LESSONS_CHECK, &|footer| lessons::lessons_block(dispatch, footer)),
        gated(conformance::CONFORMANCE_CHECK, &|footer| conformance::conformance_block(dispatch, footer)),
        gated(ui::UI_CHECK, &|footer| ui::ui_block(dispatch, footer)),
        gated(seeds::SEEDS_CHECK, &|footer| seeds::seeds_block(dispatch, footer)),
        gated(background::BACKGROUND_RUN_CHECK, &|footer| background::background_run_block(prompt, footer)),
        gated(restore::PATH_RESTORE_CHECK, &|footer| restore::path_restore_block(prompt, footer)),
        gated(tests::TESTS_CHECK, &|footer| tests::tests_block(dispatch, footer)),
        gated(orders::READONLY_ORDERS_CHECK, &|footer| orders::read_only_orders_block(&facts.label, prompt, footer)),
        gated(brief::BRIEF_CHECK, &|footer| brief::brief_block(dispatch, &projects(facts), footer)),
        env.timed("prior-work", || prior_work_check(facts)),
        rulings_check(facts, report),
        gated(framework::FRAMEWORK_CHECK, &|footer| framework::framework_block(dispatch, footer)),
        env.timed("decisions", || decisions_check(facts, report)),
        gated(fixed_look::FIXED_LOOK_CHECK, &|footer| fixed_look::fixed_look_block(dispatch, footer)),
        env.timed("handoff", || handoff_check(facts)),
    ];
    if let Some(warning) = hook_dispatch_rules::dispatch_pin_push::pin_push_note(prompt) {
        report.note(warning);
    }
    let blocks: Vec<String> = blocks.into_iter().flatten().collect();
    report.say_unavailable(facts, !blocks.is_empty());
    blocks
}

#[cfg(test)]
mod named_path_tests {
    use super::named_paths;

    #[test]
    fn a_path_of_another_host_is_never_looked_up() {
        for other in [r"\\host\share", "//host/share", r"/\host\share", r"\/host/share", r"\\?\C:\repo", "/??/UNC/host/share"] {
            for prompt in [format!("Work in {other} now."), format!("[tree: {other}]"), format!("`{other}`")] {
                let held = named_paths(&prompt);
                assert!(held.iter().all(|path| !path.starts_with("//") && !path.starts_with("/\\") && !path.contains('?') && !path.starts_with('\\')), "{prompt}: {held:?}");
            }
        }
        assert_eq!(named_paths(r"Work in D:/dev/a, or C:\b\c."), ["D:/dev/a", r"C:\b\c"]);
    }
}
