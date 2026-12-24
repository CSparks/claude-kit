//! What one dispatch check reads: the call, the checkout it was made in and the kit it runs from.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::dispatch::dispatch_job::dispatch_job;
use kit_store::dispatch::gate_jobs;
use kit_store::frameworks::frameworks::{frameworks_for, Framework};
use kit_store::questions::dispatch_target::{declared_tree_root, dispatch_target_root};
use kit_store::tickets::dispatch_ladder::Ladder;
use kit_store::tickets::model_tag::Definitions;
use serde_json::Value;

use crate::js::first;

#[derive(Clone, Copy)]
pub struct Dispatch<'a> {
    /// The git root of the session.
    pub root: &'a str,
    /// The tool input of the delegation.
    pub input: &'a Value,
    /// `input.prompt || input.message`.
    pub prompt: &'a str,
    pub env: &'a Env,
    /// The plugin folder whose code is running.
    pub kit_root: &'a str,
}

/// The kit's `frameworks/` folder.
pub fn frameworks_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "frameworks"])
}

/// The capability table for a reader that only names a model from it and judges nothing; a check reads
/// [`Dispatch::ladder`], whose error refuses.
pub(crate) fn read_ladder(env: &Env, kit_root: &str) -> Option<Ladder> {
    gate_jobs::read_ladder(&Definitions { env, kit_root }).ok()
}

impl<'a> Dispatch<'a> {
    pub fn definitions(&self) -> Definitions<'a> {
        Definitions { env: self.env, kit_root: self.kit_root }
    }

    /// The capability table job of the delegation, "" when it names none.
    pub fn job(&self) -> String {
        dispatch_job(&self.definitions(), self.root, self.input)
    }

    /// The capability table. An error means it cannot be read: a check that needs it refuses.
    pub fn ladder(&self) -> io::Result<Ladder> {
        gate_jobs::read_ladder(&self.definitions())
    }

    pub fn frameworks(&self, root: &str) -> Vec<Framework> {
        frameworks_for(root, &frameworks_dir(self.kit_root))
    }

    /// `String(input.subagent_type || input.agent_type || '').trim()`.
    pub fn agent_type(&self) -> &'a str {
        jstext::trim(first(self.input, &["subagent_type", "agent_type"]))
    }

    /// The type as a refusal names it, `(default)` when the call names none.
    pub fn agent_label(&self) -> &'a str {
        Some(first(self.input, &["subagent_type", "agent_type"])).filter(|t| !t.is_empty()).unwrap_or("(default)")
    }

    pub fn description(&self) -> &'a str {
        first(self.input, &["description"])
    }

    /// The checkout the tree tag names, "" otherwise.
    pub fn declared_tree(&self) -> String {
        declared_tree_root(self.input, self.env)
    }

    /// The checkout the agent works in.
    pub fn target_root(&self) -> String {
        dispatch_target_root(self.root, self.input, self.env)
    }

    /// The declared tree, else the session's.
    pub fn tree_or_root(&self) -> String {
        Some(self.declared_tree()).filter(|t| !t.is_empty()).unwrap_or_else(|| self.root.to_string())
    }
}
