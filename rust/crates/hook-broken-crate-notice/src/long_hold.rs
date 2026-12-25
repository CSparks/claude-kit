//! The long-hold notices of a session (scripts/broker/long-hold-notice.mjs writes them): a build past 5 minutes that
//! others wait for. The session's main thread is told each one once, so it can decide; nothing is stopped.

use std::fs;

use kit_base::jspath::{join, Style};
use kit_base::Env;
use kit_broker::slots::build_slot_dir::slot_dir;

const DIR_NAME: &str = "long-hold-notices";
const PENDING: &str = ".notice";
const TOLD: &str = "told";

/// The texts not yet told to `session`, each renamed as told. With no folder this is one failed listing.
pub(crate) fn take(env: &Env, session: &str) -> Option<String> {
    let entries = fs::read_dir(join(Style::native(), &[&slot_dir(env), DIR_NAME])).ok()?;
    let prefix = format!("{session}--");
    let texts: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with(&prefix) && name.ends_with(PENDING)
        })
        .filter_map(|entry| {
            let told = entry.path().with_extension(TOLD);
            fs::rename(entry.path(), &told).ok()?;
            fs::read_to_string(told).ok()
        })
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n"))
}
