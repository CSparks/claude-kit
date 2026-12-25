//! The project's decisions with their frontmatter, read once for every section that lists some of them, and the line that
//! says which could not be judged.

use std::collections::HashMap;
use std::sync::Arc;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::cache::{fronts, Front, Unavailable, Wanted};
use kit_store::dispatch::superseded_decisions::whole_superseded_ids;
use kit_store::tickets::id_utils::read_id_config;

use crate::Ctx;

const VOID: [&str; 3] = ["rejected", "withdrawn", "retired"];
const UNREAD_SHOWN: usize = 4;

pub type Decisions = Arc<Result<Vec<Front>, Unavailable>>;

/// The id prefix of the project at `root`.
pub fn scope(root: &str) -> String {
    read_id_config(std::path::Path::new(&jspath::join(Style::native(), &[root, ".ai"]))).key
}

pub fn decisions(env: &Env, root: &str) -> Decisions {
    env.once("orient-decisions", root, |env| Arc::new(fronts(env, &scope(root), &Wanted { stores: &["decisions"], ..Wanted::default() })))
}

/// The title of a decision, or the name of its file when it has none.
pub fn title(decision: &Front) -> &str {
    let file = decision.file.rsplit(['/', '\\']).next().unwrap_or_default();
    if decision.title.is_empty() { file.strip_suffix(".md").unwrap_or(file) } else { &decision.title }
}

/// `field: true` or `yes`.
pub fn is_set(decision: &Front, field: &str) -> bool {
    let value = decision.field(field).to_ascii_lowercase();
    ["true", "yes"].iter().any(|word| {
        value.strip_prefix(word).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
    })
}

/// Each decision that a later one, itself in force, replaces whole, with those that do.
pub fn replacements(decisions: &[Front]) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for by in decisions.iter().filter(|d| !d.id.is_empty() && !VOID.contains(&d.status.as_str())) {
        for id in whole_superseded_ids(by.field("supersedes")) {
            out.entry(id).or_default().push(by.id.clone());
        }
    }
    out
}

/// `n (ids)` of the items whose frontmatter the database has not read, "" for none.
pub fn unread(items: &[Front]) -> String {
    let ids: Vec<&str> = items.iter().filter(|item| item.fields.is_none()).map(|item| item.id.as_str()).collect();
    let more = if ids.len() > UNREAD_SHOWN { ", ..." } else { "" };
    match ids.len() {
        0 => String::new(),
        count => format!("{count} ({}{more})", ids[..count.min(UNREAD_SHOWN)].join(", ")),
    }
}

/// Said once, above the lists it is about.
pub fn notice(ctx: &mut Ctx) {
    let lists = "identity, standing, recent, ruled-not-built and promotion lists";
    let line = match decisions(&ctx.call.env, &ctx.root).as_ref() {
        Err(why) => format!("!! {lists}: {why}"),
        Ok(found) => match unread(found) {
            none if none.is_empty() => return,
            some => format!("!! {lists} INCOMPLETE: the database has not read the frontmatter of decisions {some} yet"),
        },
    };
    ctx.out.push(line);
}
