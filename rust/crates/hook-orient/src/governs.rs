//! How many open tickets and decisions govern the files being changed (`governing` of scripts/q-governing.mjs).

use kit_store::cache::{fronts, Front, Wanted};

use crate::decision_facts::scope;
use crate::Ctx;

fn norm(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.strip_prefix("./").unwrap_or(&path).trim_end_matches('/').to_string()
}

/// `text` against a pattern whose `*` stands for anything, letter case apart.
fn matches(pattern: &str, text: &str) -> bool {
    let (pattern, text) = (pattern.to_lowercase(), text.to_lowercase());
    let parts: Vec<&str> = pattern.split('*').collect();
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else { return false };
    let Some(rest) = text.strip_prefix(first) else { return false };
    if parts.len() == 1 {
        return rest.is_empty();
    }
    let Some(mut middle) = rest.strip_suffix(last) else { return false };
    parts[1..parts.len() - 1].iter().all(|part| match middle.find(part) {
        Some(at) => {
            middle = &middle[at + part.len()..];
            true
        }
        None => false,
    })
}

/// True when the pattern names the file, a folder around it, a folder in it, or matches it.
pub fn covers(pattern: &str, file: &str) -> bool {
    let (pattern, file) = (norm(pattern), norm(file));
    if pattern.is_empty() || file.is_empty() {
        return false;
    }
    let inside = |inner: &str, outer: &str| inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'));
    if let Some(star) = pattern.find('*') {
        let top = file.split('/').next().unwrap_or("");
        let literal = norm(&pattern[..star]);
        return matches(&pattern, &file)
            || matches(&pattern, &format!("{top}/x"))
            || (!literal.is_empty() && (literal == file || inside(&literal, &file)));
    }
    pattern == file || inside(&file, &pattern) || inside(&pattern, &file)
}

fn governs(item: &Front, files: &[&String]) -> bool {
    let scope = item.field("scope").to_lowercase();
    item.list("files").iter().chain(&item.list("paths")).any(|pattern| files.iter().any(|file| covers(pattern, file)))
        || (!scope.is_empty() && files.iter().any(|file| norm(file).to_lowercase().contains(&scope)))
}

/// True for a path whose last part ends in `.` and letters or digits.
fn is_file(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, end)| !end.is_empty() && end.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn section(ctx: &mut Ctx) {
    let files: Vec<&String> = ctx.changed.iter().filter(|path| is_file(path)).collect();
    if files.is_empty() {
        return;
    }
    let wanted = Wanted { keys: &["files", "paths", "scope"], in_force: true, ..Wanted::default() };
    let line = match fronts(&ctx.call.env, &scope(&ctx.root), &wanted) {
        Err(why) => format!("!! items governing the changed files: {why}"),
        Ok(found) => {
            let count = found.iter().filter(|item| governs(item, &files) && !ctx.shown_decisions.contains(&item.id)).count();
            let unread = found.iter().filter(|item| item.fields.is_none()).count();
            let missed = if unread > 0 { format!(" ({unread} more not judged: the database has not read their frontmatter yet)") } else { String::new() };
            if count == 0 && unread == 0 {
                return;
            }
            format!("--- GOVERNS what you're touching: {count} item(s) — q governing <path> to inspect{missed} ---")
        }
    };
    ctx.out.push(String::new());
    ctx.out.push(line);
}
