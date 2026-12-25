//! SessionStart: the framework pin of a consumer project (hooks/framework-pin.mjs, KIT-D141): pin, origin/main, the
//! delta, the crates that may break and a conflict forecast. It writes no tree; it wires an unwired submodule pre-push
//! gate.
//!
//! All of it is one background fact per submodule: the start waits for no program. It prints the last answer with its age,
//! and the session's next event says what a newer one adds.

use hook_core::{Answer, Call, Check, Verdict};
use hook_session_rules::framework_pin::submodule::submodule_path;
use kit_background_facts::{pending, unsaid, Facts, Kind, Known, SHARED};
use kit_base::jspath::{self, Style};
use kit_store::frameworks::frameworks::{frameworks_for, Framework};

mod consumers;
mod delta;
mod render;
mod slow;
mod trust;
mod wiring;

pub const CHECK: &dyn Check = &FrameworkPin::with(&SHARED);

const CHECK_ID: &str = "pin-report";
const TITLE: &str = "FRAMEWORK PIN (KIT-D141)";
/// Short, so a start after a pull or a new pin hears of it.
const PIN: Kind = Kind { name: "framework-pin-report", stale_after_ms: 60_000, limit_ms: 90_000 };

/// The check over the background facts it asks.
pub struct FrameworkPin {
    facts: &'static Facts,
}

fn lines(known: &Known) -> Option<Vec<String>> {
    serde_json::from_str(&known.value).ok()
}

impl FrameworkPin {
    pub const fn with(facts: &'static Facts) -> FrameworkPin {
        FrameworkPin { facts }
    }

    fn report(&self, call: &Call, root: &str, framework: Framework, sub_path: String) -> String {
        let (env, now) = (&call.env, call.clock.now_ms);
        let sub = jspath::join(Style::native(), &[root, &sub_path]);
        let (consumer, frameworks) = (root.to_string(), frameworks_dir(&call.kit_root));
        let known = self.facts.ask(&PIN, &sub, env, now, move |run| {
            serde_json::to_string(&slow::report(run, &consumer, &sub_path, &framework, &frameworks)?).ok()
        });
        let told = known.as_ref().and_then(lines);
        let before = told.clone().unwrap_or_default();
        let say = move |known: &Known| {
            let new = unsaid(&before, &lines(known).unwrap_or_default());
            (!new.is_empty()).then(|| format!("{TITLE}: {}", new.join("\n"))).into_iter().collect()
        };
        self.facts.follow([call.payload.session_id(), &sub], &PIN, env, now, known.as_ref(), say);
        match (known, told) {
            (Some(known), Some(told)) => format!("--- {TITLE}, {} ---\n{}", known.checked(now), told.join("\n")),
            _ => pending(TITLE),
        }
    }
}

fn frameworks_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "frameworks"])
}

impl Check for FrameworkPin {
    fn name(&self) -> &'static str {
        "framework-pin"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        if root.is_empty() {
            return Ok(Answer::pass());
        }
        let blocks: Vec<String> = frameworks_for(&root, &frameworks_dir(&call.kit_root))
            .into_iter()
            .filter_map(|framework| submodule_path(&root, &framework).map(|sub_path| self.report(call, &root, framework, sub_path)))
            .collect();
        if blocks.is_empty() {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().print(&format!("{}\n", blocks.join("\n"))))
    }
}
