//! The trait a ported hook has.

use kit_store::hook_limits::fails_closed;

use crate::answer::Answer;
use crate::budget::Budget;
use crate::call::Call;
use crate::payload::Event;

/// Any error. `?` turns one into it, and `"text".into()` makes one from words.
pub type CheckError = Box<dyn std::error::Error + Send + Sync>;

/// An `Err` skips the check: the call goes on, the fault is filed under [`Check::check_id`] and the agent is told.
pub type Verdict = Result<Answer, CheckError>;

/// One hook script. Several sessions run the same value at once, so it holds nothing but constants.
///
/// The events and tools a hook answers, its place in the order and its time limit are the core's, taken from
/// `hooks/hooks.json` and `hooks/lib/hook-limits.mjs`: a check does not state them. A hook wired to several events reads
/// [`Call::event`].
pub trait Check: Send + Sync {
    /// The script's name without `.mjs`: `context7-ledger`.
    fn name(&self) -> &'static str;

    /// The id the script passes to `checkFault` for an error of the whole hook; often its `CHECK` constant.
    fn check_id(&self) -> &'static str;

    fn run(&self, call: &Call) -> Verdict;

    /// What `run` may cost when it finds nothing to say. A hook that must start a program there says so here, with the
    /// reason beside it. `hook-service` proves the budget of every hook on its list.
    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    /// What `run` may cost on this call. A hook that takes a dear path for few calls names them here and nowhere else,
    /// so a run on any other call that costs too much still counts as an excess.
    fn budget_for(&self, _call: &Call) -> Budget {
        self.budget()
    }

    /// What stands for the answer when [`Check::run`] panicked or passed its limit; `run` may still be going then. A
    /// check that fails closed (hooks/lib/hook-limits.mjs) refuses here unless the unjudged call could have done no harm, and refuses when
    /// this gives no answer either. Any other lets the call pass and records what it left unjudged.
    fn at_limit(&self, _call: &Call) -> Answer {
        unsettled(self.name(), self.check_id())
    }

    /// Whether what `run` does on `event` is bookkeeping whose answer no agent reads: the service then answers the event
    /// first, runs it after, and holds the session's next event until it is done.
    fn after_answer(&self, _event: Event) -> bool {
        false
    }

    /// Some check of this event refused the call, so it never ran: forget what `run` kept for after it.
    fn call_refused(&self, _call: &Call) {}

    /// The check ends before the event's other checks start: it may wait while the tree changes, and they judge the tree
    /// as it is afterwards.
    fn runs_first(&self) -> bool {
        false
    }

    /// How long `run` waited on this call, as for a build to end; asked after it. A wait is no cost of the check
    /// ([`crate::Run::ms`]).
    fn waited_ms(&self, _call: &Call) -> u32 {
        0
    }
}

/// The answer of a check that did not settle a call it left unfinished.
pub(crate) fn unsettled(name: &str, check_id: &str) -> Answer {
    if !fails_closed(&script_of(name)) {
        return Answer::pass();
    }
    Answer::refuse(format!(
        "\nBLOCKED: this call could not be checked (check-id {check_id}): the check passed its time limit or crashed. Run it again when the machine is less loaded; if it repeats, report it to the coordinator.\n"
    ))
}

/// The script a check is the port of.
pub fn script_of(name: &str) -> String {
    format!("{name}.mjs")
}
