//! The edits of one message stand together. A message that edits another writer's file takes none of its edits
//! (KIT-T2581): each edit asks its message's other files the question their own edits would get, until one of them has
//! landed. Its first edit lands only when no build compiles any of its files, and the crates the message edits are marked
//! as on their way until its last edit is answered, so a build that asks meanwhile waits for all of them (KIT-T2592).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use hook_core::CheckError;
use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{dirname, slashed, Style};
use kit_base::local_path::LocalPath;
use kit_broker::build_globs::is_build_input;
use kit_broker::slots::admitted_edit::{mark_tree, message_mark, unmark_call};
use kit_broker::slots::build_write_hold::unmark_admitted;
use kit_broker::slots::landed_edits::any_landed;
use kit_broker::slots::tree_hold::Tree;
use kit_broker::slots::write_window::Place;
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::subagent_transcript::{message_edits, MessageEdits};
use kit_store::tool_writes::writer_id;
use serde_json::{Map, Value};

use crate::{removed_in_use, Edit, Refused, HOLDER_CHECK};

/// The crate whose build reads `file`. Build output under `target/` is no part of a crate.
fn source_crate(file: &str) -> Option<String> {
    let root = removed_in_use::crate_root(file).filter(|_| is_build_input(file))?;
    let is_output = slashed(file.strip_prefix(&root).unwrap_or(file)).starts_with("/target/");
    (!is_output).then_some(root)
}

impl<'a> Edit<'a> {
    /// Read again only when the transcript has grown: one judgement asks for it several times. An edit whose answer the
    /// transcript does not hold yet counts as landed by the note made when it did.
    fn message(&self) -> Option<Rc<MessageEdits>> {
        let read = || {
            let mut message = message_edits(&self.call.transcript(), self.call.payload.tool_use_id())?;
            message.landed |= any_landed(&message.ahead, &writer_id(self.session, &self.agent), self.now, self.place());
            Some(Rc::new(message))
        };
        let transcript = LocalPath::full(&self.call.transcript())?;
        let size = transcript.metadata().ok()?.len();
        let mut kept = self.read_message.borrow_mut();
        if kept.as_ref().is_none_or(|(at, _)| *at != size) {
            *kept = Some((size, read()));
        }
        kept.as_ref().and_then(|(_, message)| message.clone())
    }

    /// The path a call of the message names; None for one of another machine, which nothing here may ask about.
    fn local(&self, named: &str) -> Option<LocalPath> {
        LocalPath::of(named, &self.call.cwd).filter(LocalPath::stays_local)
    }

    /// The edits sent behind this one in its message, each with the file it names. The transcript holds them when the
    /// first is judged, except those the model is still sending.
    pub(crate) fn later_edits(&self) -> Vec<(LocalPath, Map<String, Value>)> {
        let named = |input: &Map<String, Value>| {
            let file = input.get("file_path").or_else(|| input.get("path")).and_then(Value::as_str)?;
            Some((self.local(file)?, input.clone()))
        };
        self.message().map_or_else(Vec::new, |message| message.later.iter().filter_map(named).collect())
    }

    /// The other files of this one's crate that the message edits, relative to the repo: those of the edits refused ahead
    /// of this one, and those of the edits still to come.
    pub(crate) fn refused_and_later_of_the_crate(&self) -> (Vec<String>, Vec<String>) {
        let crate_of = |file: &str| source_crate(file).map(|root| slashed(&root).to_lowercase());
        let (Some(message), Some(own)) = (self.message(), crate_of(&self.file)) else { return Default::default() };
        let of_the_crate = |file: LocalPath| {
            let file = file.into_string();
            (crate_of(&file).as_ref() == Some(&own)).then(|| repo_relative(&file, &self.call.env))
        };
        let refused = message.refused.iter().filter_map(|file| of_the_crate(self.local(file)?)).collect();
        let later = self.later_edits().into_iter().filter_map(|(file, _)| of_the_crate(file)).collect();
        (refused, later)
    }

    fn place(&self) -> Place<'_> {
        Place { cwd: &self.call.cwd, env: &self.call.env }
    }

    /// The guarded edits `message` makes of its other files.
    fn others_of(&self, message: &MessageEdits) -> Vec<Edit<'a>> {
        let mut seen = HashSet::from([self.file.clone()]);
        let mut others: Vec<Edit> = message.files.iter().filter_map(|file| Edit::writing(self.call, file)).filter(|other| seen.insert(other.file.clone())).collect();
        others.retain(Edit::is_guarded);
        others.iter_mut().for_each(|other| other.now = self.now);
        others
    }

    /// The refusal of this edit for the file of another edit of its message. Nothing is noted of that file.
    pub(crate) fn held_later_in_message(&self, writer: &str) -> Result<Option<Refused>, CheckError> {
        let Some(message) = self.message().filter(|message| !message.landed) else { return Ok(None) };
        let mut others = self.others_of(&message);
        for at in 0..others.len() {
            let other = &mut others[at];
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

    /// The build compiling another file of a message none of whose edits has landed: the first would leave it half made.
    pub(crate) fn held_for_the_others(&self, holds: &[Value]) -> Result<Option<Value>, CheckError> {
        if holds.is_empty() {
            return Ok(None);
        }
        let Some(message) = self.message().filter(|message| !message.landed) else { return Ok(None) };
        for other in self.others_of(&message).iter().filter(|other| is_build_input(&other.file)) {
            if let Some(hold) = other.compiled_by(Some(holds))?.filter(|_| !(other.at().unreachable)(&other.file)) {
                return Ok(Some(hold));
            }
        }
        Ok(None)
    }

    /// Marks each crate a message of several edits writes sources of.
    fn mark_crates(&self, message: &MessageEdits, writer: &str) -> Result<(), CheckError> {
        let sources: Vec<String> = message.files.iter().filter_map(|file| self.local(file)).map(LocalPath::into_string).filter(|file| is_build_input(file)).collect();
        if sources.len() < 2 {
            return Ok(());
        }
        // Files of one folder are of one crate.
        let one_of_each: HashMap<String, &String> = sources.iter().map(|file| (dirname(Style::native(), file), file)).collect();
        let roots: HashSet<String> = one_of_each.into_values().filter_map(|file| source_crate(file)).collect();
        for root in roots {
            mark_tree(&Tree { root, recursive: true }, writer, &message_mark(&message.message), self.now, self.place())?;
        }
        Ok(())
    }

    /// Marks the crates of the message's other edits as on their way.
    pub(crate) fn mark_the_message(&self, writer: &str) -> Result<(), CheckError> {
        match self.message() {
            Some(message) => self.mark_crates(&message, writer),
            None => Ok(()),
        }
    }

    /// No edit of the message is on its way.
    pub(crate) fn unmark_the_message(&self, writer: &str) {
        if is_gate_dry_run(&self.call.env) {
            return;
        }
        unmark_admitted(&self.file, writer, self.at());
        if let Some(message) = self.message() {
            unmark_call(&message_mark(&message.message), self.place());
        }
    }

    /// Takes back the marks of an edit that waits. Once one of the message's edits has landed, the mark of its crates
    /// stays: the builds it holds back are the ones that would compile the half.
    pub(crate) fn unmark_waiting(&self, writer: &str) {
        unmark_admitted(&self.file, writer, self.at());
        if let Some(message) = self.message().filter(|message| !message.landed) {
            unmark_call(&message_mark(&message.message), self.place());
        }
    }

    /// Renews the mark of a half landed message, which would lapse in a long wait.
    pub(crate) fn keep_the_message(&self, writer: &str) {
        if let Some(message) = self.message().filter(|message| message.landed) {
            // One that cannot be written lapses, and a build compiles without waiting.
            drop(self.mark_crates(&message, writer));
        }
    }
}
