//! The trait a ported hook has.

use crate::answer::Answer;
use crate::call::Call;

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
}
