//! SessionStart: the framework pin of a consumer project (hooks/framework-pin.mjs, KIT-D141): pin, origin/main, the
//! delta, the crates that may break and a conflict forecast. It writes no tree; it wires an unwired submodule pre-push
//! gate.
//!
//! The pin is read at the start of the session. The fetch and the forecast are background facts: the start prints the
//! last known answer with its age. A repo that consumes no framework starts no program.

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_session_rules::framework_pin::state::read_pin_state;
use hook_session_rules::framework_pin::submodule::{broker_holds, submodule_path};
use kit_background_facts::{Facts, SHARED};
use kit_base::jspath::{self, Style};
use kit_store::frameworks::frameworks::{frameworks_for, Framework};

mod consumers;
mod delta;
mod render;
mod slow;
mod trust;
mod wiring;

pub const CHECK: &dyn Check = &FrameworkPin::with(&SHARED);

/// The check over the background facts it asks.
pub struct FrameworkPin {
    facts: &'static Facts,
}

impl FrameworkPin {
    pub const fn with(facts: &'static Facts) -> FrameworkPin {
        FrameworkPin { facts }
    }
}

const CHECK_ID: &str = "pin-report";
/// Once a session, in a consumer: the pin, the delta, the pre-push gate and each other consumer's pin ask git.
const REPORT_BUDGET: Budget = Budget { ms: 20_000, starts: 40 };

fn frameworks_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "frameworks"])
}

impl FrameworkPin {
    fn report(&self, call: &Call, root: &str, framework: &Framework, sub_path: &str) -> String {
        let env = &call.env;
        let name = framework.submodule.as_deref().unwrap_or("");
        let sub = jspath::join(Style::native(), &[root, sub_path]);
        let held = broker_holds(root, name).is_some();
        let state = read_pin_state(root, sub_path, held, env);
        let comparable = state.gitlink_known && !state.origin.is_empty();
        let delta = if comparable && state.behind > 0 {
            delta::pin_delta(root, &sub, &state.gitlink, &state.origin, env)
        } else {
            delta::Delta::default()
        };
        let skip = env.get("CLAUDE_KIT_PIN_FETCH") == Some("0");
        // A checkout that is not verified gets no further git: no fetch, no forecast, no wiring.
        let known = (!state.unverified).then(|| slow::ask(self.facts, [root, sub_path, name], &sub, skip, call)).flatten();
        let docs = frameworks_dir(&call.kit_root);
        let others = consumers::other_consumer_pins(root, framework, &|path| frameworks_for(path, &docs), env);
        let hooks = if state.unverified { String::new() } else { wiring::hook_wiring_line(root, sub_path, &docs, env) };
        render::render(&render::Block {
            name,
            state: &state,
            delta: &delta,
            known: known.as_ref(),
            skip,
            held,
            others: &others,
            hooks: &hooks,
            fetch_age_ms: slow::ref_age_ms(&sub, call.clock.now_ms),
            sub_path,
        })
    }
}

impl Check for FrameworkPin {
    fn name(&self) -> &'static str {
        "framework-pin"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn budget(&self) -> Budget {
        REPORT_BUDGET
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        if root.is_empty() {
            return Ok(Answer::pass());
        }
        let mut blocks = Vec::new();
        for framework in frameworks_for(&root, &frameworks_dir(&call.kit_root)) {
            if call.time_is_up() {
                break;
            }
            if let Some(sub_path) = submodule_path(&root, &framework) {
                blocks.push(self.report(call, &root, &framework, &sub_path));
            }
        }
        if blocks.is_empty() {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().print(&format!("{}\n", blocks.join("\n"))))
    }
}
