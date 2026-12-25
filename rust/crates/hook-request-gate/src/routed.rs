//! Whether the turn routed the request (hooks/lib/request-routing.mjs and the stores): a command that writes the work
//! store, a dispatch carrying his words, or an item of a capture store changed since he typed it.

use std::path::Path;
use std::sync::LazyLock;

use hook_core::Call;
use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_shell::command_leads::command_leads;
use kit_store::cache::{is_indexed, project_items, Query, Unavailable};
use kit_store::questions::q_framework::framework_stores;
use kit_store::registry::{project_ai_dirs, read_registry, registry_path};
use kit_store::tickets::id_utils::read_id_config;
use regex::Regex;

const ROUTING_VERBS: [&str; 10] = ["new", "request", "note", "notes", "epic", "question", "comment", "criterion", "decide", "triage"];
const FLAGS_WITH_VALUE: [&str; 2] = ["--root", "--project"];
const QUOTE_WORDS: usize = 6;
const WHOLE_MESSAGE_MIN_CHARS: usize = 12;
/// The stores a new request is written to as a fresh file; tickets are edited by ordinary work every turn.
const CAPTURE_STORES: [&str; 4] = ["inbox", "decisions", "requests", "questions"];
/// The stores of another project, which routine work does not touch.
const ROUTED_STORES: [&str; 5] = ["inbox", "tickets", "decisions", "questions", "notes"];
const NOT_CAPTURES: [&str; 4] = ["README", "_TEMPLATE", "INDEX", "REGRESSIONS"];
const KIT_PROJECT: &str = "claude-kit";
const CLOCK_SKEW_MS: i64 = 1500;

static RECEIPT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\[no-?capture(?-u:\b)|(?:→|->)\s*[^\n]*(?-u:\b)(logged|filed|captured|routed|recorded|opened|amended)(?-u:\b)|(?-u:\b){ID_CITE_SRC}(?-u:\b)[^\n]*(?-u:\b)(logged|filed|captured|recorded|amended|created|opened)(?-u:\b)"
    ))
    .ok()
});

/// A routing receipt or an explicit dismissal in a reply.
pub fn has_receipt(reply: &str) -> bool {
    RECEIPT.as_ref().is_some_and(|re| re.is_match(reply))
}

fn unquoted(word: &str) -> &str {
    word.trim_matches(['"', '\''])
}

fn verb(args: &[String]) -> &str {
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if FLAGS_WITH_VALUE.contains(&word.as_str()) {
            words.next();
        } else if !word.starts_with('-') {
            return unquoted(word);
        }
    }
    ""
}

/// `cap`, or a `t` verb that records an item or a comment, however it is run.
pub fn by_command(commands: &[String]) -> bool {
    commands.iter().flat_map(|command| command_leads(command)).any(|lead| {
        let (script, rest) = match lead.tool.as_str() {
            "cap" | "t" => (lead.tool.clone(), lead.args.as_slice()),
            "node" if !lead.args.is_empty() => {
                let file = unquoted(&lead.args[0]).replace('\\', "/").rsplit('/').next().unwrap_or("").to_lowercase();
                let Some(name) = file.strip_suffix(".mjs").filter(|n| matches!(*n, "cap" | "t")) else { return false };
                (name.to_string(), &lead.args[1..])
            }
            _ => return false,
        };
        script == "cap" || ROUTING_VERBS.contains(&verb(rest))
    })
}

fn words(text: &str) -> Vec<String> {
    let kept = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '\'';
    text.to_lowercase().split(|c| !kept(c)).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// A dispatch prompt that carries his words.
pub fn by_dispatch(prompts: &[String], asked: &str) -> bool {
    let message = words(asked);
    prompts.iter().any(|prompt| {
        if prompt.to_ascii_lowercase().contains("[maintainer-words:") {
            return true;
        }
        let body = format!(" {} ", words(prompt).join(" "));
        let holds = |run: &[String]| body.contains(&format!(" {} ", run.join(" ")));
        if message.len() < QUOTE_WORDS {
            return message.join(" ").len() >= WHOLE_MESSAGE_MIN_CHARS && holds(&message);
        }
        message.windows(QUOTE_WORDS).any(holds)
    })
}

fn changed_since(call: &Call, root: &str, stores: &[&str], since_ms: i64) -> Result<bool, Unavailable> {
    let items = match project_items(&call.env, root, Query { stores, ..Query::default() }) {
        Ok(items) => items,
        // A database that answers and holds no file of the project says it has no items, which is no capture.
        Err(why) => {
            let ai = jspath::join(Style::native(), &[root, ".ai"]);
            let scope = read_id_config(Path::new(&ai)).key;
            return if is_indexed(&call.env, &scope) == Ok(false) { Ok(false) } else { Err(why) };
        }
    };
    let oldest = (since_ms - CLOCK_SKEW_MS) as f64;
    Ok(items.iter().any(|(item, _)| {
        // The files directly in a store: what moved into a folder below it was not written there as a capture.
        let name = item.file.split_once('/').map(|(_, name)| name).filter(|name| !name.contains('/'));
        let counted = name.is_some_and(|name| name.ends_with(".md") && !NOT_CAPTURES.iter().any(|not| name.to_ascii_uppercase().starts_with(not)));
        counted && item.mtime_ms >= oldest
    }))
}

/// An item of the repo's own capture stores changed since he typed.
pub fn captured(call: &Call, root: &str, since_ms: i64) -> Result<bool, Unavailable> {
    changed_since(call, root, &CAPTURE_STORES, since_ms)
}

/// The projects whose stores the session may route to: its frameworks', the kit's and any a command named.
fn other_projects(call: &Call, root: &str, commands: &[String]) -> Vec<String> {
    let named_flag = Regex::new(r#"--project[ =]["']?([0-9A-Za-z_-]+)"#).ok();
    let mut named = vec![KIT_PROJECT.to_string()];
    for command in commands {
        named.extend(named_flag.iter().flat_map(|re| re.captures_iter(command)).map(|m| m[1].to_lowercase()));
    }
    let frameworks = jspath::join(Style::native(), &[&call.kit_root, "frameworks"]);
    let mut dirs: Vec<String> = framework_stores(root, &frameworks).into_iter().map(|f| f.ai_dir).collect();
    dirs.extend(call.env.non_empty("CLAUDE_KIT_BUG_STORE").map(|store| jspath::join(Style::native(), &[store, ".ai"])));
    let registry = read_registry(&registry_path(&call.env));
    dirs.extend(project_ai_dirs(&registry).into_iter().filter(|(name, _)| named.contains(&name.to_lowercase())).map(|(_, dir)| dir));
    let own = jspath::resolve(Style::native(), root, &[".ai"]).to_lowercase();
    let mut projects: Vec<String> = dirs
        .iter()
        .map(|dir| jspath::resolve(Style::native(), "", &[dir]))
        .filter(|dir| dir.to_lowercase() != own)
        .map(|dir| jspath::dirname(Style::native(), &dir))
        .collect();
    projects.sort();
    projects.dedup();
    projects
}

/// An item of another project's store changed since he typed. A store the database does not hold counts for nothing.
pub fn routed_elsewhere(call: &Call, root: &str, since_ms: i64, commands: &[String]) -> bool {
    other_projects(call, root, commands).iter().any(|other| changed_since(call, other, &ROUTED_STORES, since_ms).unwrap_or(false))
}
