//! The build broker's state as the hooks read it: queues, locks, build slots, budgets and results.

pub mod alias;
pub mod broker_calls;
pub mod build_budget;
pub mod build_globs;
pub mod build_output;
pub mod build_probes;
pub mod build_scripts;
pub mod build_wrap;
pub mod builds;
pub mod cargo_lock;
pub mod config;
pub mod config_schema;
pub mod config_yaml;
pub mod finished_log;
pub mod flags;
pub mod gate_check;
pub mod glob;
pub mod jobs;
pub mod js_value;
pub mod lock;
pub mod no_remote;
pub mod path_relative;
pub mod pipeline_config;
pub mod red_run;
pub mod result;
pub mod rust_modules;
pub mod slots;
#[cfg(test)]
mod scratch;
