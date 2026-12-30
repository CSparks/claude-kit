//! What the project's tickets say back to a session: comments that mention it (scripts/comments.mjs) and tickets asked
//! for again (scripts/asked-again.mjs). Both come from the database.

use kit_store::cache::{commented_tickets, fronts, Front, Wanted};
use kit_store::comments::{acknowledged, parse_comments};
use kit_store::questions::bill_of_work::AWAITING_BILL;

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

fn agent(ctx: &Ctx) -> String {
    let env = &ctx.call.env;
    let named = env.non_empty("KIT_AGENT").or_else(|| env.non_empty("CLAUDE_AGENT")).map_or("", str::trim);
    if named.is_empty() { DEFAULT_AGENT } else { named }.to_string()
}

pub fn mentions(ctx: &mut Ctx) {
    let agent = agent(ctx);
    // The open-work block has already said why the database did not answer.
    let Ok(found) = commented_tickets(&ctx.call.env, &scope(&ctx.root), &format!("@{agent}")) else { return };
    let acknowledged = acknowledged(&ctx.root, &agent);
    let unread: Vec<String> = found
        .iter()
        .flat_map(|(id, body)| parse_comments(body).into_iter().map(move |c| (format!("{id}#{}", c.ordinal), c)))
        .filter(|(named, c)| c.mentions(&agent) && !acknowledged.contains(named))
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
