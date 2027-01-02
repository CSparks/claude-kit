//! Keeps the orientation inside what the harness inlines (hooks/lib/orient-budget.mjs): the lowest-priority blocks
//! are cut to a header, a few lines and a pointer to the full text.

use kit_background_facts::line;
use kit_base::jspath::{self, Style};
use kit_base::paths::project_name;
use kit_base::{jstext, stat_cache};

use crate::Ctx;

pub const ORIENT_BUDGET_BYTES: usize = 6500;
pub const COST_LINE_RESERVE_BYTES: usize = 256;

struct Demote {
    /// The start of the block's header; the header is compared in lower case when `any_case`.
    head: &'static str,
    any_case: bool,
    keep: usize,
    /// Lines that stay when every block is cut as far as it goes.
    floor: usize,
    command: &'static str,
    last_resort: bool,
}

const fn rule(head: &'static str, keep: usize) -> Demote {
    Demote { head, any_case: false, keep, floor: 0, command: "", last_resort: false }
}

const fn listed(head: &'static str, keep: usize, command: &'static str) -> Demote {
    Demote { head, any_case: false, keep, floor: 0, command, last_resort: false }
}

/// Lowest priority first.
const DEMOTE: &[Demote] = &[
    rule("--- IDENTITY & PROCESS", 1),
    rule("--- RETRIEVAL FIRST", 0),
    rule("--- READ AND WRITE", 0),
    rule("--- BILL OF WORK", 0),
    listed("--- UNREAD", 0, "`q mentions claude`"),
    listed("!! ZOMBIE DOING", 0, "`t status <id> todo|review`"),
    listed("--- OPEN kit tickets", 0, "`q open`"),
    rule("--- FRAMEWORK DRIFT", 4),
    listed("--- UN-PROMOTED MAINTAINER RULINGS", 0, "`t triage`; they bind"),
    rule("--- Kit decisions", 2),
    rule("--- SEARCH WITH q", 0),
    rule("--- LIVE agents", 0),
    rule("--- FRAMEWORK CONTRACT", 10),
    rule("--- FRAMEWORK LESSONS", 12),
    listed("--- OPEN, awaiting a bill of work", 2, "`q open`"),
    listed("--- RULED, NOT BUILT", 2, "`t revise <id> --ticket <ticket>`"),
    listed("--- SIGNED, NOT BUILT", 2, "`q code \"signed_by:\" --kind ticket`"),
    listed("--- RED BY DESIGN", 3, "`t red-by-design list`"),
    listed("--- UNPROMOTED KIT/FRAMEWORK DECISIONS", 2, "`q recent 30d`"),
    Demote { head: "--- decisions (recent)", any_case: true, keep: 1, floor: 0, command: "`q recent 30d`", last_resort: false },
    rule("--- Lineage", 0),
    rule("--- Plan-of-record", 1),
    rule("--- DOC TREE", 2),
    rule("--- STANDING decisions", 2),
    rule("--- EARLIER UNCOMMITTED WORK", 4),
    rule("--- Recent commits", 2),
    rule("--- Working tree", 3),
    rule("--- Open work", 5),
    // The newest session entry is never cut away.
    Demote { head: "--- .ai/SESSION.md", any_case: false, keep: 4, floor: 1, command: "", last_resort: false },
    rule("!! SESSION.md is STALE", 3),
    rule("!! FRESH COMMITS", 3),
    Demote { head: "--- In-flight agents", any_case: false, keep: 3, floor: 0, command: "", last_resort: true },
];

impl Demote {
    fn matches(&self, header: &str) -> bool {
        if self.any_case {
            header.to_lowercase().starts_with(self.head)
        } else {
            header.starts_with(self.head)
        }
    }
}

/// True for a line that opens a block of its own.
pub fn starts_block(line: &str) -> bool {
    ["--- ", "!! ", "=== "].iter().any(|start| line.starts_with(start))
}

#[derive(Clone)]
struct Block {
    lines: Vec<String>,
    /// The body before the first cut, and the rows the last cut kept.
    cut: Option<(Vec<String>, usize)>,
}

impl Block {
    fn body(&self) -> Vec<String> {
        match &self.cut {
            Some((original, _)) => original.clone(),
            None => self.lines[1..].iter().filter(|line| !jstext::trim(line).is_empty()).cloned().collect(),
        }
    }

    fn bytes(&self) -> usize {
        self.lines.iter().map(|line| line.len() + 1).sum::<usize>().saturating_sub(1)
    }

    fn shortened(&self, rule: &Demote, keep: usize, pointer: &str) -> Block {
        let body = self.body();
        let command = if rule.command.is_empty() { String::new() } else { format!(" — {}", rule.command) };
        let mut lines = vec![self.lines[0].clone()];
        lines.extend(body.iter().take(keep).cloned());
        lines.push(format!("  … (+{} lines){command}{pointer}", body.len().saturating_sub(keep)));
        Block { lines, cut: Some((body, keep)) }
    }
}

fn size(blocks: &[Block]) -> usize {
    blocks.iter().map(|block| block.bytes() + 1).sum()
}

/// The text within `budget` bytes where the demotable blocks allow it, and whether any was cut.
pub fn fit(text: &str, budget: usize, pointer: &str) -> (String, bool) {
    if text.len() <= budget {
        return (text.to_string(), false);
    }
    let mut blocks: Vec<Block> = Vec::new();
    for line in text.split('\n') {
        match blocks.last_mut() {
            Some(block) if !starts_block(line) => block.lines.push(line.to_string()),
            _ => blocks.push(Block { lines: vec![line.to_string()], cut: None }),
        }
    }
    let mut demoted = false;
    for headers_only in [false, true] {
        for rule in DEMOTE {
            let keep = if headers_only { rule.floor } else { rule.keep };
            for at in 0..blocks.len() {
                if size(&blocks) <= budget || !rule.matches(&blocks[at].lines[0]) {
                    continue;
                }
                let kept = blocks[at].cut.as_ref().map_or_else(|| blocks[at].body().len(), |(_, kept)| *kept);
                if kept <= keep {
                    continue;
                }
                let cut = blocks[at].shortened(rule, keep, pointer);
                if cut.bytes() >= blocks[at].bytes() {
                    continue;
                }
                if rule.last_resort {
                    let with_cuts: Vec<Block> = blocks
                        .iter()
                        .map(|b| if rule.matches(&b.lines[0]) && b.body().len() > keep { b.shortened(rule, keep, pointer) } else { b.clone() })
                        .collect();
                    if size(&with_cuts) > budget {
                        continue;
                    }
                }
                blocks[at] = cut;
                demoted = true;
            }
        }
    }
    let text = blocks.iter().map(|block| block.lines.join("\n")).collect::<Vec<_>>().join("\n");
    (text, demoted)
}

/// `ctx.out` as one text within the budget; the whole of it is kept on disk when anything was cut.
pub fn fit_and_keep(ctx: &mut Ctx) -> String {
    let full = ctx.out.join("\n");
    let dir = stat_cache::cache_dir(&ctx.call.env, &ctx.call.kit_root);
    let file = jspath::join(Style::native(), &[&dir, &format!("orient-{}.txt", project_name(&ctx.root))]);
    // The rule block, when it travels here, is not the orientation's to cut or to pay for.
    let rules: usize = ctx.out.iter().filter(|part| part.starts_with("=== STANDING RULES")).map(|part| part.len() + 1).sum();
    let (mut text, demoted) = fit(&full, ORIENT_BUDGET_BYTES - COST_LINE_RESERVE_BYTES + rules, "");
    if demoted {
        text.push_str(&format!("\nCut lines are whole in {file}"));
    }
    if demoted && std::path::Path::new(&dir).is_absolute() && !ctx.call.time_is_up() {
        // Without the file the pointer is dead; the trimmed text still stands.
        let keep = move || drop(std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, &full)));
        // A process that ends with its answer would take a thread with it.
        if line::is_open() {
            let _ = std::thread::Builder::new().name("orientation-text".into()).spawn(keep);
        } else {
            keep();
        }
    }
    text
}
