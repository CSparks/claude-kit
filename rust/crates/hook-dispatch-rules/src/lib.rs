//! The rules the dispatch, question and protocol hooks share: every check of a delegation's brief, the printed gate
//! protocol, and the readiness and grounding judges of a questionnaire. One module per JavaScript file, same name.
//!
//! A dispatch check takes a [`Dispatch`] and the footer its refusal ends with, and returns the refusal or `None`.

pub mod context;
mod js;

pub mod brief_grounding;
pub mod capability_stale;
pub mod commit_cite_keys;
pub mod design_rulings;
pub mod dispatch_background_run;
pub mod dispatch_brief;
pub mod dispatch_conformance;
pub mod dispatch_decisions;
pub mod dispatch_difficulty;
pub mod dispatch_escalation;
pub mod dispatch_fixed_look;
pub mod dispatch_framework;
pub mod dispatch_holder;
pub mod dispatch_label;
pub mod dispatch_lessons;
pub mod dispatch_path_restore;
pub mod dispatch_pin_push;
pub mod dispatch_prior_work;
pub mod dispatch_readonly_orders;
pub mod dispatch_rulings;
pub mod dispatch_seeds;
pub mod dispatch_tests;
pub mod dispatch_tree_project;
pub mod dispatch_ui;
pub mod dispatch_worker;
pub mod dispatch_worldgen;
pub mod gate_protocol;
pub mod live_roster;
pub mod model_lineup;
pub mod question_clause_grounding;
pub mod question_ready;
pub mod question_standalone;
pub mod question_summary_kept;
pub mod refused_draft;
pub mod shared_run;
pub mod stems;
pub mod store_docs;
pub mod vendor_route;

pub use context::Dispatch;
