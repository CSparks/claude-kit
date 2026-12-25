//! The plan-of-record gists (lib/orient/record.mjs): SESSION.md, ROADMAP.md and the lineage line.

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::config::read_lineage;
use kit_store::session::session_mtime_ms;

use crate::{clip, Ctx};

const SESSION_GIST_LINES: usize = 6;
const ROADMAP_GIST_LINES: usize = 8;
const LINE_MAX: usize = 120;
const SESSION_LINE_MAX: usize = LINE_MAX * 3;
/// A clipped last line shorter than this says nothing.
const PARTIAL_LINE_MIN: usize = LINE_MAX / 2;
const ELLIPSIS: &str = "…";
const MS_PER_DAY: f64 = 86_400_000.0;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The first of these files that exists.
pub fn first_existing(files: &[String]) -> Option<&String> {
    files.iter().find(|file| std::path::Path::new(file).exists())
}

/// `line` cut to at most `room` bytes, ending in "…" when cut.
fn clip_bytes(line: &str, room: usize) -> String {
    if line.len() <= room {
        return line.to_string();
    }
    let mut end = room.saturating_sub(ELLIPSIS.len()).min(line.len());
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ELLIPSIS}", &line[..end])
}

/// Up to six lines of a SESSION.md that are neither blank nor lines of the kit's template.
pub fn session_gist(text: &str, template: &str) -> Vec<String> {
    let fixed: Vec<&str> = template.split('\n').map(jstext::trim).filter(|line| !line.is_empty()).collect();
    let budget = text.split('\n').take(SESSION_GIST_LINES).map(|l| clip(l, SESSION_LINE_MAX)).collect::<Vec<_>>().join("\n").len();
    let mut shown: Vec<String> = Vec::new();
    let mut used = 0;
    for line in text.split('\n') {
        if shown.len() >= SESSION_GIST_LINES {
            break;
        }
        let trimmed = jstext::trim(line);
        if trimmed.is_empty() || fixed.contains(&trimmed) {
            continue;
        }
        let room = budget.saturating_sub(used + usize::from(!shown.is_empty()));
        let row = clip_bytes(&clip(line, SESSION_LINE_MAX), room);
        if row != line && row.len() < PARTIAL_LINE_MIN {
            break;
        }
        used = budget - room + row.len();
        shown.push(row);
    }
    shown
}

pub fn session(ctx: &mut Ctx) {
    let file = join(&[&ctx.root, ".ai", "SESSION.md"]);
    let Some(text) = ctx.call.file_text(&file) else { return };
    ctx.out.push(String::new());
    let written_ms = session_mtime_ms(&ctx.root);
    if ctx.last_commit_s.is_some_and(|commit| written_ms < commit as f64 * 1000.0) {
        let days = ((ctx.call.clock.now_ms as f64 - written_ms) / MS_PER_DAY).floor().max(0.0);
        ctx.out.push(format!("!! SESSION.md is STALE ({days}d, older than the last commit) — reconcile it to the work below before trusting it."));
    }
    ctx.out.push("--- .ai/SESSION.md (last session's state: context, not orders; confer before acting on its next steps; flush: t session at every commit, landing, decision; first lines) ---".into());
    let template = join(&[&ctx.call.kit_root, "project-template", ".ai", "SESSION.md"]);
    let gist = session_gist(&text, &std::fs::read_to_string(template).unwrap_or_default());
    let shown = gist.len();
    if shown > 0 {
        ctx.out.push(gist.join("\n"));
    }
    let total = text.split('\n').count();
    if total > shown {
        ctx.out.push(format!("  … ({total} lines total) — full: read .ai/SESSION.md"));
    }
}

pub fn roadmap(ctx: &mut Ctx) {
    let files = [join(&[&ctx.root, ".ai", "ROADMAP.md"]), join(&[&ctx.root, "ROADMAP.md"])];
    let Some(file) = first_existing(&files) else { return };
    let text = ctx.call.file_text(file);
    let text = text.as_deref().unwrap_or("");
    let head = text.split('\n').take(ROADMAP_GIST_LINES).collect::<Vec<_>>().join("\n");
    ctx.block("--- Plan-of-record (ROADMAP — current milestone) ---", [head]);
    let total = text.split('\n').count();
    if total > ROADMAP_GIST_LINES {
        ctx.out.push(format!("  … ({total} lines total) — full: head .ai/ROADMAP.md"));
    }
}

pub fn lineage(ctx: &mut Ctx) {
    let found = read_lineage(&ctx.root);
    if found.is_empty() {
        return;
    }
    let mut roles: Vec<&str> = found.iter().map(|l| l.role.as_str()).filter(|r| !r.is_empty()).collect();
    roles.sort_unstable();
    roles.dedup();
    let roles = if roles.is_empty() { String::new() } else { format!(": {}", roles.join(", ")) };
    ctx.block(&format!("--- Lineage ({} relation(s){roles}) — full: read .ai/lineage.yml ---", found.len()), []);
}
