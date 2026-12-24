//! The printed protocol and the compaction digest of the gates.

use std::io;

use kit_store::dispatch::gate_jobs::{job_ids, jobs_section};
use kit_store::tickets::gate_tokens::{printed, Token, JOB};
use kit_store::tickets::model_tag::Definitions;
use regex::Captures;

use super::gates::{gates, Gate, GateCheck, Protocol};
use super::LADDER_CHECK;
use crate::dispatch_conformance::{conformance_tests_for, CONFORMANCE_CHECK};
use crate::js::{len16, re};

const CHECK_COLUMN: usize = 30;
const TAG_COLUMN: usize = 60;
const DIGEST_WIDTH: usize = 128;
const DIGEST_PLACEHOLDER_WORDS: usize = 3;

fn pad_end(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(len16(text))))
}

fn project_wants(protocol: &Protocol, check: &str, root: Option<&str>) -> Vec<String> {
    let Some(root) = root.filter(|r| !r.is_empty() && check == CONFORMANCE_CHECK) else { return Vec::new() };
    let names: Vec<String> = conformance_tests_for(root, protocol.kit_root).iter().map(|n| format!("`{n}`")).collect();
    if names.is_empty() {
        return Vec::new();
    }
    let lead = if names.len() > 1 { "one of " } else { "" };
    vec![format!("in this project: name {lead}{} in the brief (the exact string the check matches)", names.join(", "))]
}

fn check_lines(protocol: &Protocol, check: &GateCheck, root: Option<&str>) -> Vec<String> {
    let mut wants = check.wants.clone();
    wants.extend(project_wants(protocol, check.check, root));
    let indent = " ".repeat(CHECK_COLUMN);
    let head = pad_end(&format!("  {}", check.check), CHECK_COLUMN);
    let mut lines = vec![format!("{head}{}", wants.first().map_or("", String::as_str))];
    lines.extend(wants.iter().skip(1).map(|line| format!("{indent}{line}")));
    lines.extend(check.tokens.iter().map(|t| format!("{indent}tag: {}", printed(t, protocol.clock).0)));
    lines
}

/// A digest placeholder keeps its first few words.
fn digest_form(form: &str) -> String {
    re!("<([^<>]*)>")
        .replace_all(form, |found: &Captures| {
            let words: Vec<&str> = found[1].split(' ').collect();
            if words.len() <= DIGEST_PLACEHOLDER_WORDS {
                return found[0].to_string();
            }
            let head = words[..DIGEST_PLACEHOLDER_WORDS].join(" ");
            format!("<{} …>", re!(r"(?:,|\s+or)$").replace(&head, ""))
        })
        .into_owned()
}

/// Entries after `head`, first fit, joined by "; "; every line but the last ends with ";".
fn pack_entries(head: &str, entries: &[String], indent: &str) -> Vec<String> {
    let joined = |line: &(String, bool), e: &str| format!("{}{}{e}", line.0, if line.1 { "; " } else { " " });
    let mut lines: Vec<(String, bool)> = vec![(head.to_string(), false)];
    for e in entries {
        match lines.iter().position(|line| len16(&joined(line, e)) < DIGEST_WIDTH) {
            Some(at) => lines[at] = (joined(&lines[at], e), true),
            None => lines.push((format!("{indent}{e}"), true)),
        }
    }
    let last = lines.len() - 1;
    lines.into_iter().enumerate().map(|(i, (text, _))| if i < last { format!("{text};") } else { text }).collect()
}

/// One entry per distinct first tag form, as `check/check: form`.
fn digest_entries(protocol: &Protocol, gate: &Gate) -> Vec<String> {
    let mut by_form: Vec<(String, Vec<String>)> = Vec::new();
    for c in &gate.checks {
        let Some(first) = c.tokens.first() else { continue };
        let model = (c.check == LADDER_CHECK)
            .then(|| c.wants.first().and_then(|w| re!(r"pass (model:[^;]*?) on every call").captures(w)).map(|m| m[1].to_string()))
            .flatten();
        let shown: Vec<&Token> = c.digest_tokens.clone().unwrap_or_else(|| vec![*first]);
        let forms = c.digest_form.map_or_else(
            || shown.iter().map(|t| digest_form(&printed(t, protocol.clock).0)).collect::<Vec<_>>().join(" or "),
            digest_form,
        );
        let form = model.map_or_else(|| forms.clone(), |m| format!("{m} or {forms}"));
        match by_form.iter().position(|(known, _)| *known == form) {
            Some(at) => by_form[at].1.push(c.check.to_string()),
            None => by_form.push((form, vec![c.check.to_string()])),
        }
        if let Some(note) = &c.digest_note {
            let checks = vec![format!("{} tiers", c.check)];
            match by_form.iter().position(|(known, _)| known == note) {
                Some(at) => by_form[at].1 = checks,
                None => by_form.push((note.clone(), checks)),
            }
        }
    }
    by_form.into_iter().map(|(form, checks)| format!("{}: {form}", checks.join("/"))).collect()
}

/// The few lines a compaction start prints: per gate, the tag each check takes; a repeated entry is listed once.
pub fn gate_digest(protocol: &Protocol) -> Vec<String> {
    let all = gates();
    let names: Vec<&str> = all.iter().map(|g| g.name).collect();
    let mut shown: Vec<String> = Vec::new();
    let mut out = vec![format!("GATE DIGEST (a tag listed once serves every gate taking it; read q gates {} before the first call):", names.join("|"))];
    for gate in &all {
        let entries: Vec<String> = digest_entries(protocol, gate)
            .into_iter()
            .filter(|e| {
                let fresh = !shown.contains(e);
                if fresh {
                    shown.push(e.clone());
                }
                fresh
            })
            .collect();
        if !entries.is_empty() {
            out.extend(pack_entries(&format!("{}:", gate.name), &entries, "  "));
        }
    }
    out
}

/// The printable protocol of one gate, `None` for an unknown name; with a root, the conformance row names that
/// checkout's test. An unreadable capability table is an error.
pub fn gate_text(protocol: &Protocol, name: &str, root: Option<&str>) -> io::Result<Option<String>> {
    let Some(gate) = gates().into_iter().find(|g| g.name == name) else { return Ok(None) };
    let definitions = Definitions { env: protocol.env, kit_root: protocol.kit_root };
    let mut tags: Vec<(String, String)> = Vec::new();
    for token in gate.checks.iter().flat_map(|c| c.tokens.iter()) {
        let (form, mut meaning) = printed(token, protocol.clock);
        if token.key == JOB.key {
            meaning = format!("{meaning}; ids: {}", job_ids(&definitions)?.join(", "));
        }
        match tags.iter_mut().find(|(known, _)| *known == form) {
            Some(tag) => tag.1 = meaning,
            None => tags.push((form, meaning)),
        }
    }
    let mut lines = vec![
        format!("GATE {name}: {}", gate.title),
        format!("hooks: {}", gate.hooks.join(", ")),
        "A rejection lists every requirement that failed; satisfy all of them, then resend once. A block is satisfied, never routed around.".to_string(),
        String::new(),
        "REQUIREMENTS".to_string(),
    ];
    lines.extend(gate.checks.iter().flat_map(|c| check_lines(protocol, c, root)));
    if let Some(reminder) = gate.reminder {
        lines.extend([String::new(), format!("REMEMBER: {reminder}")]);
    }
    if !tags.is_empty() {
        lines.extend([String::new(), "ACCEPTED TAG FORMS (exact; in the prompt unless noted)".to_string()]);
        lines.extend(tags.iter().map(|(form, meaning)| format!("{}{meaning}", pad_end(&format!("  {form}  "), TAG_COLUMN))));
    }
    if name == "agent" {
        lines.push(String::new());
        lines.extend(jobs_section(&definitions, root)?);
    }
    lines.push(String::new());
    Ok(Some(lines.join("\n")))
}
