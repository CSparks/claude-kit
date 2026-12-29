//! A message that edits another writer's file takes none of its edits (KIT-T2581): each edit asks its message's other
//! files the question their own edits would get, until one of them has landed.

use std::collections::HashSet;

use hook_core::CheckError;
use kit_broker::build_globs::is_build_input;
use kit_store::subagent_transcript::message_edits;

use crate::{removed_in_use, Edit, Refused, HOLDER_CHECK};

impl<'a> Edit<'a> {
    /// The refusal of this edit for the file of another edit of its message. Nothing is noted of that file.
    pub(crate) fn held_later_in_message(&self, writer: &str) -> Result<Option<Refused>, CheckError> {
        let Some(edits) = message_edits(&self.call.transcript(), self.call.payload.tool_use_id()).filter(|edits| !edits.landed) else {
            return Ok(None);
        };
        let mut seen = HashSet::from([self.file.clone()]);
        let mut others: Vec<Edit> = edits.files.iter().filter_map(|file| Edit::writing(self.call, file)).filter(|other| seen.insert(other.file.clone())).collect();
        for at in 0..others.len() {
            let other = &mut others[at];
            other.now = self.now;
            if !other.is_guarded() {
                continue;
            }
            let Some(Refused::SameFile { text, others: holders }) = other.taken()? else { continue };
            let text = format!(
                "BLOCKED: this message also edits {}, which is another writer's, so {} is refused: none of its edits is taken (check-id {HOLDER_CHECK}, KIT-T2581).\n  Send the edits that do not depend on that file in a new message.\n{text}",
                other.rel, self.rel
            );
            let mut roots: Vec<String> = std::iter::once(self).chain(&others).filter(|edit| is_build_input(&edit.file)).filter_map(|edit| removed_in_use::crate_root(&edit.file)).collect();
            roots.sort();
            roots.dedup();
            self.hold_back_the_message(writer, &roots);
            return Ok(Some(Refused::Message { text, others: holders }));
        }
        Ok(None)
    }
}
