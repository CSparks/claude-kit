//! The paths of a commit that belong to another writer: another session's, another agent's, and staged ones nobody of this
//! turn wrote.

use std::path::Path;

use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_shell::source_path::is_generated_path;
use kit_store::dispatch::live_claims::overlapping_holders;
use kit_store::frameworks::path_overlap::overlaps;
use kit_store::frameworks::turn_writes::{foreign_paths, turn_start_ms, turn_writes};
use kit_store::kit_checkout::is_kit_checkout;
use kit_store::session_overlap::{drop_doubted, overlap_lines, OverlapQuery};

use crate::claims::{foreign, foreign_message, quoted, unclaimed, unclaimed_message};
use crate::gate::{more, Commit, MAX_SHOWN};
use crate::commits::Spec;
use crate::repo::{unanswered, STAGED};
use crate::staged_patch::ROUTE;

fn unread_claims(error: &std::io::Error) -> String {
    format!(
        "\nBLOCKED: what other writers hold could not be read, so nobody can say whether this commit takes their work.\n\n  {error}\n\nRun the commit again. If it is refused again and every path is yours, add [commit-foreign: <reason>] to the message.\n"
    )
}

impl Commit<'_> {
    /// Source another session wrote: in the kit's checkout by live claim, elsewhere by this session's write ledger.
    pub fn foreign_session(&mut self) -> Option<String> {
        let (root, session) = (self.repo.root, self.call.payload.session_id());
        let judged = if self.spec == Spec::Unread {
            match self.repo.lines(&STAGED) {
                Ok(staged) => staged,
                Err(why) => return Some(unanswered(&why)),
            }
        } else {
            self.changed.clone()
        };
        let kit = is_kit_checkout(Path::new(root));
        let now = self.call.clock.now_ms;
        // Files this session is credited with too: held only because the commit does not name them.
        let mut to_name: Vec<String> = Vec::new();
        let holders = if kit {
            // Which session's kit script wrote a file is not known here (kit-script-writes.mjs has no port): the claim stands.
            let authored_by_other = |_: &str, _: &str, _: &str| false;
            let query = OverlapQuery {
                holders: &self.writer.holders,
                turns: &self.turns,
                tree: root,
                session,
                paths: &judged,
                now_ms: now,
                env: self.repo.env,
                authored_by_other: &authored_by_other,
            };
            match overlapping_holders(&query, self.writer.agent, &content_hash_of) {
                // Only a commit that names the file itself says which of two credited sessions it belongs to.
                Ok(found) => {
                    let cleared = drop_doubted(&query, found.clone(), &judged);
                    let held = drop_doubted(&query, found, &self.named());
                    let still = |f: &String| cleared.iter().any(|h| h.files.contains(f));
                    to_name = held.iter().flat_map(|h| h.files.iter()).filter(|f| !still(f)).cloned().collect();
                    held
                }
                Err(error) => return Some(unread_claims(&error)),
            }
        } else {
            Vec::new()
        };
        let mut paths: Vec<String> = if kit {
            holders.iter().flat_map(|h| h.files.iter().cloned()).collect()
        } else {
            foreign_paths(&self.turns, root, &judged, session, self.repo.env)
        };
        paths.retain(|f| !self.excluded("commit-foreign", f) && !is_generated_path(f, self.repo.env));
        if paths.is_empty() {
            return None;
        }
        let why = if kit { "have uncommitted changes from another live session (KIT-D155)" } else { "were not written by this session (KIT-T407)" };
        let mut lines = vec![String::new(), format!("BLOCKED: {} path(s) in this commit {why}.", paths.len()), String::new()];
        if kit {
            lines.extend(overlap_lines(&holders, now));
        } else {
            lines.extend(paths.iter().take(MAX_SHOWN).map(|f| format!("  {f}")));
            lines.extend(more(paths.len()));
        }
        to_name.retain(|f| paths.contains(f));
        to_name.sort();
        to_name.dedup();
        if !to_name.is_empty() {
            let files: Vec<String> = to_name.iter().map(|f| quoted(f)).collect();
            lines.extend([
                String::new(),
                format!("{} of them are credited to this session as well: a command of yours wrote them while the other session's ran.", to_name.len()),
                "A folder or `-a` does not say they are yours. Name each file after `--` in its place and they pass:".to_string(),
                format!("  {}", files.join(" ")),
            ]);
        }
        lines.extend(
            [
                "",
                "Another session's work is in this tree; a directory-wide add would publish it under your message.",
                "Stage and commit only your own files by explicit path:",
                "  git add -- <your files>   &&   git commit -m \"<msg>\" -- <your files>",
                "Foreign paths intended (e.g. a resumed session finishing earlier work): add [commit-foreign: <reason>] to the message.",
            ]
            .map(str::to_string),
        );
        lines.extend(ROUTE.map(str::to_string));
        lines.push(String::new());
        Some(lines.join("\n") + &self.footer("commit-foreign"))
    }

    pub fn other_writers(&mut self) -> Option<String> {
        if self.writer.session.is_empty() {
            return None;
        }
        match foreign(&self.writer, &self.changed) {
            Ok(mut found) => {
                found.retain(|f| !self.excluded("commit-foreign", &f.rel));
                (!found.is_empty()).then(|| foreign_message(&found, &self.changed, &self.message_arg(), &self.footer("commit-foreign")))
            }
            Err(error) => Some(unread_claims(&error)),
        }
    }

    pub fn unclaimed_staged(&mut self) -> Option<String> {
        if self.writer.session.is_empty() || matches!(self.spec, Spec::Paths(_)) {
            return None;
        }
        let mut staged = match self.repo.lines(&STAGED) {
            Ok(staged) => staged,
            Err(why) => return Some(unanswered(&why)),
        };
        staged.retain(|f| !overlaps(&self.adds, &[f]) && !self.excluded("commit-foreign", f) && !is_generated_path(f, self.repo.env));
        match unclaimed(&self.writer, &self.turns, &staged) {
            Ok(found) => (!found.is_empty()).then(|| unclaimed_message(&found, &staged, &self.message_arg(), &self.footer("commit-foreign"))),
            Err(error) => Some(unread_claims(&error)),
        }
    }

    /// A bare commit takes the whole index: the staged paths this turn did not write are named.
    pub fn warn_bare(&mut self) {
        if self.spec != Spec::Staged {
            return;
        }
        let authored = turn_writes(&self.turns, self.repo.root, turn_start_ms(&self.turns, self.repo.root));
        let foreign: Vec<&String> = self.changed.iter().filter(|f| !authored.contains(f)).collect();
        if foreign.is_empty() || authored.is_empty() {
            return;
        }
        let mut lines = vec![String::new(), format!("⚠ bare `git commit` — {} staged path(s) this turn did NOT write:", foreign.len()), String::new()];
        lines.extend(foreign.iter().take(MAX_SHOWN).map(|f| format!("  {f}")));
        lines.extend(more(foreign.len()));
        lines.extend(
            [
                "",
                "They will ride along under this commit message. If that is not intended, commit a pathspec:",
                "  git commit -m \"<msg>\" -- <the files this turn changed>",
                "",
            ]
            .map(str::to_string),
        );
        self.notes.push_str(&lines.join("\n"));
    }
}
