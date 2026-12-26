//! The long-hold notices of a session (scripts/broker/long-hold-notice.mjs writes them): a build past 5 minutes that
//! others wait for. The session's main thread is told each one once, so it can decide; nothing is stopped. An asset
//! hand-back that lacks the method's lines is left in the same folder (hook-riders asset_handback).

use std::fs;

use kit_base::jspath::{join, Style};
use kit_base::Env;
use kit_broker::slots::build_slot_dir::slot_dir;

const DIR_NAME: &str = "long-hold-notices";
const PENDING: &str = ".notice";
const TOLD: &str = "told";
/// How a notice about a build hold is named; any other notice of the folder is told as it is.
const HOLD: &str = "slot-";

/// Whether the hold in `file` still keeps others out: its build is not over, and not in its test run.
fn holds_folder(file: &str) -> bool {
    let Ok(text) = fs::read_to_string(file) else { return false };
    serde_json::from_str::<serde_json::Value>(&text).map_or(true, |hold| hold["phase"] != "running")
}

/// The texts not yet told to `session`, each renamed as told. With no folder this is one failed listing.
pub(crate) fn take(env: &Env, session: &str) -> Option<String> {
    let slots = slot_dir(env);
    let entries = fs::read_dir(join(Style::native(), &[&slots, DIR_NAME])).ok()?;
    let prefix = format!("{session}--");
    let texts: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with(&prefix) && name.ends_with(PENDING)
        })
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let hold = name.strip_prefix(&prefix)?.strip_suffix(PENDING)?;
            if hold.starts_with(HOLD) && !holds_folder(&join(Style::native(), &[&slots, hold])) {
                let _ = fs::remove_file(entry.path());
                return None;
            }
            let told = entry.path().with_extension(TOLD);
            fs::rename(entry.path(), &told).ok()?;
            fs::read_to_string(told).ok()
        })
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}
