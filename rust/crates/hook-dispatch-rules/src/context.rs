//! What one dispatch check reads: the call, the checkout it was made in and the kit it runs from.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::dispatch::dispatch_job::dispatch_job;
use kit_store::frameworks::frameworks::{frameworks_for, Framework};
use kit_store::kit_data::kit_data_text;
use kit_store::questions::dispatch_target::{declared_tree_root, dispatch_target_root};
use kit_store::tickets::dispatch_ladder::{ladder_root, parse_ladder, Ladder};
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

/// The capability table of the ladder root, `None` when its config cannot be read.
pub fn read_ladder(env: &Env, kit_root: &str) -> Option<Ladder> {
    kit_data_text(kit_root, ladder_root(env, kit_root), &[".ai", "config.yml"], env).ok().map(|text| parse_ladder(&text))
}

impl<'a> Dispatch<'a> {
    pub fn definitions(&self) -> Definitions<'a> {
        Definitions { env: self.env, kit_root: self.kit_root }
    }

    /// The capability table job of the delegation, "" when it names none.
    pub fn job(&self) -> String {
        dispatch_job(&self.definitions(), self.root, self.input)
    }

    pub fn ladder(&self) -> Option<Ladder> {
        read_ladder(self.env, self.kit_root)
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
