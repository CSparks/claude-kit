//! What waits on the maintainer in every project: tickets in review, open questions, and what a session file flags.

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::{local_files, Env};
use kit_store::js::regex;
use serde_json::{json, Value};

use crate::projects::Project;
use crate::reply::{Fault, Reply};
use crate::tickets::{body, rows, text};
use crate::title::{may_be_cut, pattern, shown};
use crate::Web;

/// Lines of a session file shown for one project.
const MOST_FLAGGED: usize = 6;
const REVIEW: &str = "SELECT i.id, i.title, i.fts_rowid, COALESCE(NULLIF(json_extract(f.fields, '$.updated'), ''), json_extract(f.fields, '$.created'), '') AS updated \
                      FROM items i LEFT JOIN item_front f ON f.scope = i.scope AND f.relpath = i.file \
                      WHERE i.scope = ?1 AND i.store = 'tickets' AND i.archived = 0 AND i.status = 'review' ORDER BY updated DESC, i.file";

fn reviews(env: &Env, project: &Project) -> Result<Vec<Value>, Fault> {
    let item = |row: &kit_store::cache::select::Record| {
        let (id, stored) = (text(row, "id"), text(row, "title"));
        let title = if may_be_cut(stored) { shown(stored, &body(env, row)?) } else { stored.to_string() };
        Ok(json!({ "kind": "review", "id": id, "title": title, "updated": text(row, "updated"), "text": format!("{id} in review — awaiting your `done`") }))
    };
    rows(env, REVIEW, &[&project.key])?.iter().map(item).collect()
}

/// The files of the question store, by name.
fn questions(ai_dir: &str) -> Vec<Value> {
    let found = local_files::entries(&jspath::join(Style::native(), &[ai_dir, "questions"]));
    let mut names: Vec<String> = found.into_iter().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let stems = names.iter().filter(|name| !name.starts_with('_')).filter_map(|name| name.strip_suffix(".md"));
    stems.map(|id| json!({ "kind": "question", "id": id, "text": format!("open question: {id}") })).collect()
}

/// The lines under each heading of the session file that says it needs the maintainer.
fn flagged(session: &str, viewer: &str) -> Vec<String> {
    let wanted = regex(&format!(r"(?i)needs?\s+(?:you|maintainer|user|{}|review|decision|approval)", regex::escape(viewer)));
    let (mut lines, mut is_wanted): (Vec<String>, bool) = (Vec::new(), false);
    for line in session.split('\n') {
        if pattern!(r"^#{1,6}\s").is_match(line) {
            is_wanted = wanted.is_match(line);
            continue;
        }
        let line = trim(line);
        if !is_wanted || line.is_empty() {
            continue;
        }
        let bullet = pattern!(r"^[-*]\s+").find(line).map(|mark| &line[mark.end()..]);
        match (bullet, lines.last_mut()) {
            (None, Some(last)) => last.extend([" ", line]),
            (bullet, _) => lines.push(bullet.unwrap_or(line).to_string()),
        }
    }
    lines.truncate(MOST_FLAGGED);
    lines
}

pub fn board(web: &Web) -> Result<Reply, Fault> {
    let (env, viewer) = (web.env(), web.viewer());
    let all = web.projects();
    let mut projects: Vec<&Project> = all.iter().collect();
    projects.sort_by(|a, b| a.name.cmp(&b.name));
    let mut board = Vec::new();
    for project in projects {
        let session = local_files::read(&jspath::join(Style::native(), &[&project.ai_dir, "SESSION.md"])).unwrap_or_default();
        let mut items = reviews(&env, project)?;
        items.extend(questions(&project.ai_dir));
        items.extend(flagged(&String::from_utf8_lossy(&session), &viewer).into_iter().map(|text| json!({ "kind": "needs", "text": text })));
        if !items.is_empty() {
            board.push(json!({ "project": project.name, "label": project.proper_name(), "active": false, "items": items }));
        }
    }
    let count = board.len();
    Ok(Reply::data(board.into(), json!({ "count": count })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_heading_flags_is_told_with_its_wrapped_lines() {
        let session = "# State\n- no\n## NEEDS ann (now)\nfirst\n- second\n  wrapped\n\n* third\n### Other\n- no\n## Needs review\n- fourth\n";
        assert_eq!(flagged(session, "ann"), ["first", "second wrapped", "third", "fourth"]);
        assert_eq!(flagged(session, "b.b"), ["fourth"]);
    }
}
