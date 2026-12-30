//! Where a draft is judged: the project whose records count, and the session whose turn it belongs to.

use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

use fancy_regex::Regex;
use hook_dispatch_rules::store_docs::store_docs;
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root};
use kit_base::served_mark::{claude_home, is_id};
use kit_base::Env;
use kit_store::questions::dispatch_target::{is_openable, tree_token};
use serde_json::json;

const SESSION_VARIABLE: &str = "CLAUDE_CODE_SESSION_ID";
const TRANSCRIPT_END: &str = ".jsonl";

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// The project a check run in a folder judges by.
pub struct Store {
    /// None where no adopted project is: a check that needs one judges nothing.
    pub root: Option<String>,
    /// The line that names the records judged by.
    pub text: String,
}

/// The adopted project the git root of `dir` is, if it is one.
pub fn project_at(env: &Env, dir: &str) -> Option<String> {
    Some(git_root(dir, env)).filter(|root| adopted(root))
}

pub fn store(env: &Env, dir: &str) -> Store {
    let Some(root) = project_at(env, dir) else {
        let text = format!("no project store at {dir}: the grounding gates read the decisions and open tickets of the git root they run in and judged nothing. Run this from the project's directory, or add --root <project dir>.");
        return Store { root: None, text };
    };
    let text = match store_docs(env, &root) {
        Ok(docs) => {
            let decisions = docs.iter().filter(|d| d.doc.kind == "decision").count();
            let tickets = docs.len() - decisions;
            format!("grounding judged against the store of {root}: {decisions} decisions in force, {tickets} open tickets (--root <project dir> judges another project).")
        }
        Err(why) => format!("the store of {root} could not be read, so the grounding gates judged nothing: {why}."),
    };
    Store { root: Some(root), text }
}

/// The folder at `path`, or the nearest one above it.
fn directory_of(path: &str) -> String {
    let nearest = Path::new(path).ancestors().find(|at| at.is_dir());
    nearest.map(|at| at.to_string_lossy().into_owned()).filter(|at| !at.is_empty()).unwrap_or_else(|| path.to_string())
}

/// The paths of this machine a brief names: its `[tree: <root>]`, then each absolute path in order.
fn named_paths(text: &str) -> Vec<String> {
    // From a drive, or from the root. Two slashes of either kind at the start name another host.
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?<![\w.:/\\-])(?:[A-Za-z]:[\\/]|/(?![/\\]))[^\s"'`<>|()\[\]{},;]+"#).expect("a fixed pattern"));
    let paths = PATH.find_iter(text).filter_map(|found| Some(found.ok()?.as_str().to_string()));
    std::iter::once(tree_token(&json!({ "prompt": text }))).chain(paths).filter(|path| is_openable(path)).collect()
}

/// The first project a brief names.
pub fn named_project(env: &Env, text: &str) -> Option<String> {
    let mut seen: Vec<String> = Vec::new();
    for dir in named_paths(text).iter().map(|path| directory_of(path)) {
        if !seen.contains(&dir) {
            if let Some(root) = project_at(env, &dir) {
                return Some(root);
            }
            seen.push(dir);
        }
    }
    None
}

/// The folder Claude Code keeps the transcripts of the sessions started in `dir` in.
fn transcripts_of(env: &Env, dir: &str) -> String {
    let named: String = dir
        .chars()
        .flat_map(|c| {
            let kept = c.is_ascii_alphanumeric() || matches!(c, '~' | '_' | '-');
            std::iter::repeat_n(if kept { c } else { '-' }, if kept { 1 } else { c.len_utf16() })
        })
        .collect();
    join(&[&claude_home(env), "projects", &named])
}

fn newest_in(folder: &str) -> Option<(SystemTime, String)> {
    let files = std::fs::read_dir(folder).ok()?.flatten().filter_map(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let written = entry.metadata().ok()?.modified().ok()?;
        name.ends_with(TRANSCRIPT_END).then(|| (written, join(&[folder, &name])))
    });
    files.max()
}

/// The transcript of the session this command runs in: the one its environment names, else the newest of the sessions
/// started in `dir` or in its git root. "" when there is none.
pub fn current_transcript(env: &Env, dir: &str) -> String {
    let root = git_root(dir, env);
    let folders: Vec<String> = [dir, &root].into_iter().filter(|start| !start.is_empty()).map(|start| transcripts_of(env, start)).collect();
    let own = env.non_empty(SESSION_VARIABLE).filter(|id| is_id(id)).and_then(|id| {
        let files = folders.iter().map(|folder| join(&[folder, &format!("{id}{TRANSCRIPT_END}")]));
        files.into_iter().find(|file| Path::new(file).is_file())
    });
    own.or_else(|| folders.iter().filter_map(|folder| newest_in(folder)).max().map(|(_, file)| file)).unwrap_or_default()
}

/// The session a transcript belongs to: its file's name.
pub fn session_of(transcript: &str) -> String {
    let name = jspath::basename(Style::native(), transcript);
    name.strip_suffix(TRANSCRIPT_END).unwrap_or(&name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    #[test]
    fn the_session_that_asks_is_judged_before_the_newest_one() {
        let temp = TempDir::new("gates-place");
        let work = temp.write("work/a.txt", "");
        let dir = work.trim_end_matches("a.txt").trim_end_matches(['/', '\\']).to_string();
        let mut env = Env::from_pairs([("CLAUDE_HOME", temp.path("home").as_str())]);
        assert_eq!(current_transcript(&env, &dir), "");
        let folder = transcripts_of(&env, &dir);
        std::fs::create_dir_all(&folder).unwrap();
        for (name, written) in [("own", 10), ("newest", 20)] {
            let file = std::fs::File::create(join(&[&folder, &format!("{name}.jsonl")])).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(written)).unwrap();
        }
        assert_eq!(session_of(&current_transcript(&env, &dir)), "newest");
        env.set(SESSION_VARIABLE, "own");
        assert_eq!(session_of(&current_transcript(&env, &dir)), "own");
        env.set(SESSION_VARIABLE, "of-another-project");
        assert_eq!(session_of(&current_transcript(&env, &dir)), "newest");
    }

    #[test]
    fn a_path_of_another_host_never_reaches_the_file_system() {
        for other in [r"\\host\share\repo", "//host/share/repo", r"/\host\share\repo", r"\/host/share/repo", r"\\?\C:\repo", r"\??\UNC\host\share", "/??/UNC/host/share"] {
            for text in [format!("[tree: {other}]"), format!("[tree: \"{other}\"]"), format!("Read {other} first"), format!("`{other}`"), format!("({other})"), format!("at={other}")] {
                assert_eq!(named_paths(&text), Vec::<String>::new(), "{text}");
            }
        }
        assert_eq!(named_paths(r"[tree: D:/a] Read C:\b\c.rs, then /home/d."), ["D:/a", "D:/a", r"C:\b\c.rs", "/home/d."]);
    }

    #[test]
    fn a_folder_with_no_project_is_said_to_have_none() {
        let temp = TempDir::new("gates-bare");
        let dir = temp.path("");
        let env = Env::from_process();
        let found = store(&env, &dir);
        assert!(found.root.is_none() && found.text.starts_with("no project store at "), "{}", found.text);
        assert_eq!(named_project(&env, &format!("Look at {dir} and //host/share.")), None);
    }
}
