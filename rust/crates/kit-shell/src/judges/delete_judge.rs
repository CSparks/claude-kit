//! What the source-shell gate decides about a hit that removes or hides files (hooks/lib/delete-judge.mjs): a shell
//! delete, a git call that does the same, an operand the command does not resolve, and a git call that may take files it
//! does not name.
//!
//! A named file passes only when the caller's own Edit or Write left its bytes; a call that may take unnamed files
//! passes only while no other writer is live in the checkout. The main thread's plain delete of an untracked file that
//! another writer wrote, or no tool wrote, passes once no live writer holds the file. An unreadable registry keeps the
//! refusal. A subagent never gets this lift.

use kit_base::exec::git_try;
use kit_base::jspath::{join, Style};
use kit_base::Env;
use kit_store::tool_writes::is_main_thread;
use kit_store::turn_state::TurnStore;

use super::owns_untracked_file::{delete_refusal, is_tracked, ledger_refusal, refusal as r};

const CLEAN_VERB: &str = "git clean";
const RESTORE_VERB: &str = "git restore";

/// The registry of live writers (hooks/lib/live-writers.mjs). Each answer describes the writers; an `Err` means the
/// registry could not be read, which never counts as "no writer live".
pub trait LiveWriters {
    /// The other live writers that may hold `rel`.
    fn file_holders(&self, root: &str, rel: &str, caller: &str) -> std::io::Result<Vec<String>>;
    /// `file_holders`, else every other live writer.
    fn writers_for(&self, root: &str, rel: &str, caller: &str) -> std::io::Result<Vec<String>>;
    /// Every live writer of the checkout other than the caller, read strictly.
    fn other_writers(&self, root: &str, caller: &str) -> std::io::Result<Vec<String>>;
}

/// The fields of a shell write hit that this judgement reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct Removal<'a> {
    /// An operand a variable or substitution supplies that the command does not resolve.
    pub unresolved: bool,
    /// A git call that may take files it does not name.
    pub sweep: bool,
    pub always: bool,
    /// The git verb that names one file, or empty.
    pub discard: &'a str,
    /// A plain delete.
    pub deletes: bool,
}

pub struct Judge<'a> {
    pub turns: &'a TurnStore,
    pub writers: &'a dyn LiveWriters,
    pub env: &'a Env,
}

impl Judge<'_> {
    fn main_thread_delete(&self, root: &str, rel: &str, caller: &str, refusal: &'static str) -> &'static str {
        if !(refusal == r::UNRECORDED || refusal == r::OTHER_WRITER) || !is_main_thread(caller) {
            return refusal;
        }
        let holders = if refusal == r::UNRECORDED {
            self.writers.writers_for(root, rel, caller)
        } else {
            self.writers.file_holders(root, rel, caller)
        };
        match holders {
            Ok(found) if found.is_empty() => "",
            Ok(_) => r::LIVE_WRITER,
            Err(_) => refusal,
        }
    }

    /// The main thread may restore a named tracked file when only a dead or ended writer left the changes.
    fn main_thread_restore(&self, verb: &str, root: &str, rel: &str, caller: &str, refusal: &'static str) -> &'static str {
        if verb != RESTORE_VERB || refusal != r::OTHER_WRITER || !is_main_thread(caller) {
            return refusal;
        }
        match self.writers.file_holders(root, rel, caller) {
            Ok(found) if found.is_empty() => "",
            Ok(_) => r::LIVE_WRITER,
            Err(_) => refusal,
        }
    }

    fn ledger_or_none(&self, root: &str, rel: &str, caller: &str) -> &'static str {
        if caller.is_empty() { r::NO_WRITER } else { ledger_refusal(self.turns, root, rel, caller) }
    }

    fn discard_refusal(&self, root: &str, rel: &str, caller: &str, verb: &str) -> &'static str {
        if root.is_empty() || rel.is_empty() {
            return r::MISSING;
        }
        if is_tracked(root, rel, self.env) {
            let matches_head = || git_try(&["--literal-pathspecs", "diff", "--quiet", "HEAD", "--", rel], root, self.env).ok;
            return if verb == CLEAN_VERB || matches_head() { "" } else { self.ledger_or_none(root, rel, caller) };
        }
        if !std::fs::symlink_metadata(join(Style::native(), &[root, rel])).is_ok_and(|meta| meta.is_file()) {
            return r::MISSING;
        }
        self.ledger_or_none(root, rel, caller)
    }

    /// Empty when the caller may, else why not. `rel` is the hit's path inside `root`, `caller` the writer id of the
    /// call. An `Err` is a registry a sweep could not read: the gate refuses what it cannot judge.
    pub fn delete_judgement(&self, found: &Removal, root: &str, rel: &str, caller: &str) -> std::io::Result<&'static str> {
        if found.unresolved {
            return Ok(r::UNRESOLVED);
        }
        if found.sweep {
            let wide = found.always || !self.writers.other_writers(root, caller)?.is_empty();
            return Ok(if wide { r::SWEEP } else { "" });
        }
        if !found.discard.is_empty() {
            let refusal = self.discard_refusal(root, rel, caller, found.discard);
            return Ok(self.main_thread_restore(found.discard, root, rel, caller, refusal));
        }
        if !found.deletes {
            return Ok("");
        }
        let refusal = delete_refusal(self.turns, root, rel, caller, self.env);
        Ok(self.main_thread_delete(root, rel, caller, refusal))
    }
}
