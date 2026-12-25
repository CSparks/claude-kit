//! What the project's tickets say back to a session: comments that mention it (scripts/comments.mjs) and tickets asked
//! for again (scripts/asked-again.mjs). Both come from the ticket text the database holds, read once an event.

use std::sync::{Arc, LazyLock};

use kit_store::cache::{fronts, project_documents, Document, Front, Wanted};
use kit_store::questions::bill_of_work::AWAITING_BILL;
use regex::Regex;
use serde_json::Value;

use crate::decision_facts::scope;
use crate::{clip, Ctx};

const MENTIONS_SHOWN: usize = 3;
const TEXT_MAX: usize = 80;
const LINE_MAX: usize = 120;
const REPEAT_ASKS_SHOWN: usize = 8;
const REPEAT_THRESHOLD: u64 = 2;
const REPEAT_TITLE_MAX: usize = 100;
const CLOSED: [&str; 3] = ["review", "done", "superseded"];
const ARCHIVE: &str = "tickets/archive/";
const DEFAULT_AGENT: &str = "claude";

static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-*]\s*\[([^\]]+)\]\s*\(comment\)\s*@([A-Za-z0-9_-]+):[ \t]*(.*)$").expect("fixed pattern"));
static SPILL_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^###\s+comment\s+#([0-9]+)(?-u:\b)").expect("fixed pattern"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{2,3}\s").expect("fixed pattern"));
static MENTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@([A-Za-z0-9_-]+)").expect("fixed pattern"));

type Tickets = Arc<Result<Vec<Document>, String>>;

fn tickets(ctx: &Ctx) -> Tickets {
    ctx.call.env.once("orient-tickets", &ctx.root, |env| {
        Arc::new(project_documents(env, &ctx.root, &["tickets"], &[]).map_err(|why| why.to_string()))
    })
}

#[derive(Debug, PartialEq)]
pub struct Comment {
    pub ordinal: usize,
    pub ts: String,
    pub author: String,
    /// The whole text: the block in Notes when the History line only names it.
    pub text: String,
}

/// Every authored comment of a ticket's body, oldest first.
pub fn parse_comments(body: &str) -> Vec<Comment> {
    let lines: Vec<&str> = body.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let mut spills = std::collections::HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(number) = SPILL_HEAD.captures(line).and_then(|c| c[1].parse::<usize>().ok()) else { continue };
        let text: Vec<&str> = lines[at + 1..].iter().take_while(|l| !HEADING.is_match(l)).copied().collect();
        spills.insert(number, text.join("\n").trim().to_string());
    }
    lines
        .iter()
        .filter_map(|line| COMMENT.captures(line))
        .enumerate()
        .map(|(at, c)| Comment {
            ordinal: at + 1,
            ts: c[1].trim().to_string(),
            author: c[2].to_string(),
            text: spills.get(&(at + 1)).cloned().unwrap_or_else(|| c[3].trim().to_string()),
        })
        .collect()
}

fn agent(ctx: &Ctx) -> String {
    let env = &ctx.call.env;
    let named = env.non_empty("KIT_AGENT").or_else(|| env.non_empty("CLAUDE_AGENT")).map_or("", str::trim);
    if named.is_empty() { DEFAULT_AGENT } else { named }.to_string()
}

/// The `ref`s this agent has acknowledged, from the committed receipts beside the store.
fn acked(ctx: &Ctx, agent: &str) -> Vec<String> {
    let file = std::path::Path::new(&ctx.root).join(".ai").join("read-receipts.json");
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let Ok(found) = serde_json::from_slice::<Value>(&bytes) else { return Vec::new() };
    let text = |row: &Value, key: &str| row.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let acks = found.get("acks").and_then(Value::as_array);
    acks.map(|acks| acks.iter().filter(|a| text(a, "agent") == agent).map(|a| text(a, "ref")).collect()).unwrap_or_default()
}

pub fn mentions(ctx: &mut Ctx) {
    let agent = agent(ctx);
    let found = tickets(ctx);
    // The open-work block has already said why the database did not answer.
    let Ok(found) = found.as_ref() else { return };
    let acked = acked(ctx, &agent);
    let wanted = agent.to_lowercase();
    let unread: Vec<String> = found
        .iter()
        .filter(|ticket| ticket.body.contains("(comment)"))
        .flat_map(|ticket| parse_comments(&ticket.body).into_iter().map(move |c| (format!("{}#{}", ticket.id, c.ordinal), c)))
        .filter(|(named, c)| MENTION.captures_iter(&c.text).any(|m| m[1].to_lowercase() == wanted) && !acked.contains(named))
        .map(|(named, c)| {
            let text = c.text.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("  {named} [{}] @{}: {}", c.ts, c.author, clip(&clip(&text, TEXT_MAX), LINE_MAX))
        })
        .collect();
    if unread.is_empty() {
        return;
    }
    let title = format!("--- UNREAD @{agent} mentions ({}) — comments addressed to you; ack to clear ---", unread.len());
    let mut lines: Vec<String> = unread.iter().take(MENTIONS_SHOWN).cloned().collect();
    if unread.len() > MENTIONS_SHOWN {
        lines.push(format!("  +{} more — q mentions {agent}", unread.len() - MENTIONS_SHOWN));
    }
    lines.push(format!("  ack once read: t ack <id>#<n> --agent {agent}"));
    ctx.block(&title, lines);
}

/// Open tickets asked for twice or more (`asked:`), most asked first.
pub fn asked_again(ctx: &mut Ctx) {
    let wanted = Wanted { stores: &["tickets"], keys: &["asked"], in_force: false };
    let Ok(found) = fronts(&ctx.call.env, &scope(&ctx.root), &wanted) else { return };
    let mut rows: Vec<(u64, &Front)> = found
        .iter()
        .filter(|t| !t.file.starts_with(ARCHIVE) && !CLOSED.contains(&t.status.as_str()))
        .map(|t| (t.field("asked").parse().unwrap_or(1), t))
        .filter(|(asked, _)| *asked >= REPEAT_THRESHOLD)
        .collect();
    if rows.is_empty() {
        return;
    }
    rows.sort_by_key(|(asked, _)| std::cmp::Reverse(*asked));
    ctx.out.push(format!("--- OPEN, {AWAITING_BILL}: tickets asked for again (raise to the maintainer; a repeat ask is not a signed bill) ---"));
    ctx.out.extend(rows.iter().take(REPEAT_ASKS_SHOWN).map(|(asked, t)| format!("  {} — asked {asked}x — {}", t.id, clip(&t.title, REPEAT_TITLE_MAX))));
    ctx.out.push(String::new());
}
