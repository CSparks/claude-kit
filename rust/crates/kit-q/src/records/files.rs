//! The transcripts Claude Code keeps: `<claude home>/projects/<folder>/<session>.jsonl`, and those of a session's agents in
//! `<session>/subagents/agent-<id>.jsonl` beside it.

use std::collections::BTreeSet;

use kit_base::local_files;
use kit_base::stat_cache::mtime_ms;
use kit_store::subagent_transcript::claude_home;

use crate::ctx::{dirname, join, Ctx};

const ENDING: &str = ".jsonl";
const AGENT: &str = "agent-";

#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    pub path: String,
    pub session: String,
    /// `None` for the session's own.
    pub agent: Option<String>,
    pub changed_ms: f64,
}

impl Transcript {
    /// The agent's id, or the session's.
    pub fn id(&self) -> &str {
        self.agent.as_deref().unwrap_or(&self.session)
    }

    fn of(path: String, session: &str, name: &str) -> Option<Transcript> {
        let changed_ms = mtime_ms(&local_files::metadata(&path).ok()?);
        Some(Transcript { path, session: session.to_string(), agent: name.strip_prefix(AGENT).map(str::to_string), changed_ms })
    }

    /// The transcript a path names.
    pub fn at(ctx: &Ctx, path: &str) -> Result<Transcript, String> {
        let path = ctx.local(".", path)?.to_string();
        let slashed = path.replace('\\', "/");
        let name = slashed.rsplit('/').next().unwrap_or_default().trim_end_matches(ENDING).to_string();
        let above = dirname(&dirname(&path)).replace('\\', "/");
        let session = if name.starts_with(AGENT) { above.rsplit('/').next().unwrap_or_default() } else { &name };
        Transcript::of(path.clone(), session, &name).ok_or_else(|| format!("{path} cannot be read"))
    }
}

/// Names of a folder's entries, and whether each is a folder.
fn names(dir: &str) -> Vec<(String, bool)> {
    let entries = local_files::entries(dir).into_iter().flatten();
    entries.map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.file_type().is_ok_and(|kind| kind.is_dir()))).collect()
}

fn stem(name: &str) -> Option<&str> {
    name.strip_suffix(ENDING)
}

/// Every transcript in the project folders whose name holds `project`, whatever its case.
pub fn all(ctx: &Ctx, project: Option<&str>) -> Vec<Transcript> {
    let wanted = project.map(str::to_lowercase);
    let homes: BTreeSet<String> = claude_home(&ctx.env).homes().map(|home| join(&[home, "projects"])).collect();
    let mut found = Vec::new();
    for home in homes {
        let folders = names(&home).into_iter().filter(|(name, is_dir)| *is_dir && wanted.as_ref().is_none_or(|wanted| name.to_lowercase().contains(wanted)));
        for (folder, _) in folders {
            let dir = join(&[&home, &folder]);
            for (name, is_dir) in names(&dir) {
                if is_dir {
                    let agents = join(&[&dir, &name, "subagents"]);
                    let transcripts = names(&agents).into_iter().filter_map(|(file, _)| Transcript::of(join(&[&agents, &file]), &name, stem(&file)?));
                    found.extend(transcripts);
                } else if let Some(session) = stem(&name) {
                    found.extend(Transcript::of(join(&[&dir, &name]), session, session));
                }
            }
        }
    }
    found
}
