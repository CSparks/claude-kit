//! A command that writes a log by redirect and then searches or reads it in a later segment
//! (hooks/lib/chain-producer.mjs): the refusal leads with the rewrite that filters the producer's own output.

use std::sync::LazyLock;

use kit_shell::js;
use regex::Regex;

use crate::index_answerable::path_arg;
use crate::text::{pattern, slashed};

static SEGMENT_SPLIT: LazyLock<Regex> = LazyLock::new(|| pattern(r"[{S}]*(?:&&|\|\||;|\n)[{S}]*"));
static STDERR_MERGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"[{S}]*2>&1"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| pattern(r"[{S}]+"));

/// The redirect into `file`: group 1 is the redirect itself, what follows it only says where it ends.
fn redirect_into(file: &str) -> Option<Regex> {
    let target = slashed(file);
    let target = regex::escape(target.strip_prefix("./").unwrap_or(&target));
    let space = js::SPACE_CLASS;
    Regex::new(&format!(r#"([{space}]*(?:1|&)?>>?[{space}]*["']?(?:\./)?{target}["']?)(?:[{space});&|]|$)"#)).ok()
}

/// The command through the producing segment, the redirect cut; None when no segment redirects into `file`.
pub fn chain_producer(command: &str, file: &str) -> Option<String> {
    let text = slashed(command);
    let found = redirect_into(file)?.captures(&text)?.get(1)?;
    let rest = SEGMENT_SPLIT.split(&text[found.end()..]).next().unwrap_or("");
    let joined = format!("{} {}", &text[..found.start()], STDERR_MERGE.replace_all(rest, ""));
    let squeezed = SPACES.replace_all(&joined, " ");
    let trimmed = js::trim(&squeezed);
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The block lines naming the one-call rewrite, empty when no producer writes the file.
pub fn producer_lines(command: &str, files: &[String], filter: &str, then: &str) -> Vec<String> {
    let [file] = files else { return Vec::new() };
    let Some(producer) = chain_producer(command, file) else { return Vec::new() };
    vec![
        format!("Nothing ran: the gate refuses the whole command, so the segment that writes {file} did not run either."),
        format!("  One call, the producer's own output filtered:  {producer} 2>&1 | {filter}"),
        format!("  Or keep the log: run  {producer} > {} 2>&1; echo exit=$?  then {then}.", path_arg(file)),
        String::new(),
    ]
}
