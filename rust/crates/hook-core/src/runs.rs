//! What one run of a hook cost and gave.

use crate::answer::Answer;
use crate::budget::Budget;
use crate::check::Verdict;

/// The row of the whole event: every hook, and what the core does around them.
pub const WHOLE_EVENT: &str = "(whole event)";
/// The row of the programs started for facts the event's checks share.
pub const SHARED_FACTS: &str = "(shared git facts)";
/// The row of the program that files tickets, after the answer has gone out.
pub const FILING: &str = "(filing tickets)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    /// It gave a text: context, a message, a note or a fault.
    Warned,
    /// It changed the arguments of the call.
    Changed,
    /// It refused the call, or crashed or ran out of time in a check that then refuses.
    Refused,
}

impl Did {
    pub(crate) fn of(verdict: &Verdict) -> Did {
        match verdict {
            Err(_) => Did::Warned,
            Ok(answer) if answer.is_refusal() => Did::Refused,
            Ok(answer) if answer.changed_input.is_some() => Did::Changed,
            Ok(answer) if *answer == Answer::default() => Did::Nothing,
            Ok(_) => Did::Warned,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Did::Nothing => "",
            Did::Warned => "warned",
            Did::Changed => "changed",
            Did::Refused => "refused",
        }
    }
}

/// Why a check gave no answer of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailureCause {
    TimeLimit,
    Crash,
    /// It said that it failed open.
    FailedOpen,
    /// One of its checks gave an error and was skipped.
    Fault,
}

/// A run that judged nothing. Whoever answers the event files it: the answer does not wait for that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub hook: &'static str,
    /// The check inside the hook that failed.
    pub check: String,
    pub cause: FailureCause,
    /// Where in the source it panicked, else "".
    pub place: String,
    /// What it said. It may quote a command, a path or a file, and a kit ticket is public: never file it.
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub hook: &'static str,
    /// How long it worked. What the core adds, a wait for a thread and [`crate::Check::waited_ms`] are in the row of the
    /// whole event alone.
    pub ms: f64,
    pub starts: u32,
    pub budget: Budget,
    pub did: Did,
}

impl Run {
    pub fn is_over(&self) -> bool {
        self.budget.is_passed_by(self.ms, self.starts)
    }
}
