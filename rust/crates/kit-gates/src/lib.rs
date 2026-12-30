//! `q gates reply|agent|question --draft <file>...`: what the live checks would say of a draft, every failure at once.
//!
//! Each check is the one the hook service runs, called in this program with [`GATE_DRY_RUN_ENV`] set: it reads what the
//! live check reads, its once-per-finding memory too, and files, queues and remembers nothing.
//!
//! [`GATE_DRY_RUN_ENV`]: kit_base::gate_dry_flag::GATE_DRY_RUN_ENV

mod agent;
mod judge;
mod labels;
mod moves;
mod place;
mod question;
mod reply;
mod skeleton;

use hook_core::outcome::REFUSED;
use kit_base::local_path::LocalPath;
use kit_base::{Clock, Env};
use kit_store::command::{file_error, Answer, FAILED};

pub use reply::{NOT_OF_THE_REPLY, REPLY_CHECKS};

const DRAFT: &str = "--draft";
const CHECK: &str = "--check";
const CHECK_TEXT: &str = "--check-text";
const TRANSCRIPT: &str = "--transcript";

/// One dry run as it was asked for.
pub struct Dry {
    pub env: Env,
    /// The caller's folder; a draft's relative path starts there.
    pub cwd: String,
    /// The folder the checks run in, as a live hook runs in the session's.
    pub dir: String,
    /// The project whose records `--check` and `--check-text` search.
    pub store_root: String,
    pub kit_root: String,
    pub clock: Clock,
}

impl Dry {
    fn text(&self, file: &str) -> Result<String, String> {
        let full = self.local(file)?;
        full.read().map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|why| file_error(&why, "open", full.as_str()))
    }

    fn local(&self, file: &str) -> Result<LocalPath, String> {
        LocalPath::of(file, &self.cwd).ok_or_else(|| format!("'{file}' is not on a local drive, and no other file is opened"))
    }
}

type DryRun = fn(&Dry, &str, &str) -> Answer;

/// Each gate with a dry run, how it is asked for, and the run on `(call, draft file, transcript)`.
const DRY_RUNS: [(&str, &str, DryRun); 3] = [
    ("question", "q gates question --draft <file.json>", question::draft),
    ("reply", "q gates reply --draft <reply.txt> [--transcript <file>]", reply::draft),
    ("agent", "q gates agent --draft <file.json>", agent::draft),
];

fn failed(said: String) -> Answer {
    Answer { stderr: format!("{said}\n"), code: FAILED, ..Answer::default() }
}

/// True when the words after `q gates <gate>` ask for a dry run.
pub fn is_dry_run(args: &[String]) -> bool {
    args.first().is_some_and(|flag| [DRAFT, CHECK, CHECK_TEXT].contains(&flag.as_str()))
}

/// The first UTF-16 units of a text, as `text.slice(0, units)`.
fn head(text: &str, units: usize) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(units).collect::<Vec<_>>())
}

/// The drafts of the command line and the transcript that goes with them.
fn drafts(args: &[String]) -> (Vec<&str>, &str) {
    let (mut files, mut transcript, mut takes_transcript) = (Vec::new(), "", false);
    for arg in args {
        match arg.as_str() {
            TRANSCRIPT => takes_transcript = true,
            file if takes_transcript => (transcript, takes_transcript) = (file, false),
            DRAFT => {}
            file => files.push(file),
        }
    }
    (files, transcript)
}

/// Every draft under its name; the exit code is the worst of them.
fn all(dry: &Dry, files: &[&str], transcript: &str, run: DryRun) -> Answer {
    if let [file] = files {
        return run(dry, file, transcript);
    }
    let mut all = Answer::default();
    let mut refused = 0;
    for file in files {
        let one = run(dry, file, transcript);
        refused += usize::from(one.code != 0);
        all.stdout += &format!("=== {file} ===\n{}\n", one.stdout);
        all.stderr += &one.stderr;
        all.code = all.code.max(one.code);
    }
    all.stdout += &format!("{} of {} drafts passed.\n", files.len() - refused, files.len());
    all
}

fn judge_drafts(dry: &Dry, gate: &str, args: &[String]) -> Answer {
    let Some((_, usage, run)) = DRY_RUNS.iter().find(|(name, ..)| *name == gate) else {
        let (names, usages): (Vec<&str>, Vec<&str>) = DRY_RUNS.iter().map(|(name, usage, _)| (*name, *usage)).unzip();
        return failed(format!("q gates: {DRAFT} is the dry run of {}: {}", names.join(", "), usages.join("; ")));
    };
    let (files, transcript) = drafts(args);
    if files.is_empty() {
        return failed(format!("q gates {gate} {DRAFT}: give the draft file, e.g. {usage}"));
    }
    if let Some(why) = files.iter().find_map(|file| dry.local(file).err()) {
        return failed(format!("q gates {gate} {DRAFT}: {why}"));
    }
    let transcript = match Some(transcript).filter(|file| !file.is_empty()).map(|file| dry.local(file)).transpose() {
        Ok(local) => local.map(LocalPath::into_string).unwrap_or_default(),
        Err(why) => return failed(format!("q gates {gate} {DRAFT}: {why}")),
    };
    // A check that cannot run there reads as a pass.
    if !std::path::Path::new(&dry.dir).is_dir() {
        return failed(format!("q gates {gate} {DRAFT}: {} is not a directory, so no gate can run there", dry.dir));
    }
    all(dry, &files, &transcript, *run)
}

/// Answers `q gates <gate> <flag> ...`; `args` begins with the flag. Exit code 0 passes, [`REFUSED`] refuses, 1 judged
/// nothing.
pub fn run(dry: &Dry, gate: &str, args: &[String]) -> Answer {
    let Some((flag, rest)) = args.split_first() else { return Answer::default() };
    if flag == DRAFT {
        return judge_drafts(dry, gate, rest);
    }
    let (wanted, search): (&str, fn(&Dry, &[String]) -> Answer) = if flag == CHECK { ("label", labels::check_labels) } else { ("question text", labels::check_texts) };
    if gate != "question" {
        return failed(format!("q gates: {flag} is the dry run of the question gate: q gates question {flag} \"<{wanted}>\""));
    }
    search(dry, rest)
}

fn refused(stdout: String) -> Answer {
    Answer { stdout, code: REFUSED, ..Answer::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_names_its_drafts_and_one_transcript() {
        let words = |line: &str| line.split(' ').map(str::to_string).collect::<Vec<String>>();
        assert_eq!(drafts(&words("a.txt --transcript t.jsonl b.txt --draft c.txt")), (vec!["a.txt", "b.txt", "c.txt"], "t.jsonl"));
        assert_eq!(drafts(&words("a.txt --transcript")), (vec!["a.txt"], ""));
        assert!(is_dry_run(&words("--check x")) && !is_dry_run(&words("x --draft")));
    }
}
