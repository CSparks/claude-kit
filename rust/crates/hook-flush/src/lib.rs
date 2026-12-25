//! PreCompact and Stop (hooks/flush.mjs): the resume anchor `SESSION.md` stays current. Before a compaction the
//! agent is told what to save; a stop that landed work without anchoring it, or captured a ruling it did not record,
//! is held once. The Stop also carries the UAT-day count and names gates the session never ran.
//!
//! Every path lets the call go on when it fails: a durability hook never wedges a session.

mod citations;
mod landings;
mod precompact;
mod rulings;
mod stop;
mod wiring;

use std::path::Path;

use hook_core::{Answer, Budget, Call, Check, Event, Verdict};
use kit_base::jspath::{self, Style};
use kit_broker::builds::health_read::health_warnings;
use kit_store::unbounded::unbounded_root;

pub const CHECK: &dyn Check = &Flush;

pub struct Flush;

/// The store a flush looks after: the repo's, else the catch-all of a session started outside any.
pub(crate) struct Store {
    pub root: String,
    pub unbounded: bool,
}

fn store(call: &Call) -> Option<Store> {
    if call.adopted() {
        return Some(Store { root: call.root(), unbounded: false });
    }
    unbounded_root(&call.env, &call.cwd).map(|root| Store { root, unbounded: true })
}

impl Check for Flush {
    fn name(&self) -> &'static str {
        "flush"
    }

    fn check_id(&self) -> &'static str {
        "anchor"
    }

    /// A compaction asks git for the commit and the branch its reminder names. A stop reads the anchor, the reflog and the
    /// database, and starts nothing.
    fn budget_for(&self, call: &Call) -> Budget {
        if call.event() == Event::PreCompact { Budget { ms: 1000, starts: 2 } } else { self.budget() }
    }

    fn run(&self, call: &Call) -> Verdict {
        let Some(store) = store(call) else { return Ok(Answer::pass()) };
        let mut notes = String::new();
        let anchor = jspath::join(Style::native(), &[&store.root, ".ai", "SESSION.md"]);
        if let Some(text) = call.file_text(&anchor) {
            notes.push_str(&citations::warning(call, Path::new(&store.root), &anchor, &text));
        }
        for warning in health_warnings(&store.root, &call.env) {
            notes.push_str(&format!("⚠ {warning}\n"));
        }
        if call.event().name() == "Stop" {
            return Ok(stop::answer(call, &store, notes));
        }
        let mut answer = Answer::pass().note(&notes);
        answer = answer.print(&precompact::reminder(call, &store.root));
        Ok(answer)
    }
}
