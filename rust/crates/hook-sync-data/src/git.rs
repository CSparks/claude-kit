//! The data repo's git, and its push (hooks/lib/data-sync.mjs): two machines write one repo, so the remote's commits are
//! taken in first (`replay`). Every step's exit code is checked; a step that failed ends the run.

use kit_base::runner::{run_program, Ending, Program, Ran};
use kit_base::Env;

use crate::replay::{forget_old_states, rebase_onto};
use crate::waiting::Step;

const MAX_PUSH_ATTEMPTS: usize = 3;
/// How long a call that waits for the remote may take.
const REMOTE_LIMIT_MS: u64 = 60_000;
/// Objects, index and branches are on the disk before git goes on, so after a power cut no branch names a commit that is
/// not there. No call tidies the repo up: that can take minutes and holds up the ones behind it.
///
/// Nobody sits before it: a commit is not signed, for the key may ask for its passphrase (the commits a replay makes never
/// were), and no program is asked for a login or left running to watch the files.
const SETTINGS: [&str; 14] = [
    "-c", "core.fsync=all", "-c", "core.fsyncMethod=batch", "-c", "gc.auto=0", "-c", "maintenance.auto=false",
    "-c", "commit.gpgsign=false", "-c", "core.askPass=", "-c", "core.fsmonitor=false",
];
/// So that git, its login helper and ssh fail where they would ask or open an editor.
const UNATTENDED: [(&str, &str); 5] =
    [("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never"), ("SSH_ASKPASS_REQUIRE", "never"), ("GIT_EDITOR", "true"), ("GIT_SEQUENCE_EDITOR", "true")];
/// git's exit code for a question about a ref that is not there: the upstream of a branch that has none.
const FATAL: i32 = 128;

/// `env` for a git that can ask nobody.
pub fn unattended(env: &Env) -> Env {
    let mut env = env.clone();
    env.remove("SSH_ASKPASS");
    for (name, value) in UNATTENDED {
        env.set(name, value);
    }
    env
}

pub struct Repo<'a> {
    pub root: &'a str,
    pub env: &'a Env,
    pub step: Step,
}

impl<'a> Repo<'a> {
    pub fn new(root: &'a str, env: &'a Env) -> Repo<'a> {
        Repo { root, env, step: Step::default() }
    }
}

#[derive(Debug)]
pub struct Failure {
    /// git, fetch, conflict, blocked, in-the-way, unfinished, push, merge-commit, unsupported, left-out or lost.
    pub kind: &'static str,
    pub files: Vec<String>,
    pub error: String,
}

pub fn failed(kind: &'static str, error: impl Into<String>) -> Failure {
    Failure { kind, files: Vec::new(), error: error.into() }
}

pub struct Done {
    /// -1 for a git that did not start or was ended at the limit.
    pub code: i32,
    pub out: Vec<u8>,
    pub err: String,
}

impl Done {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }
}

/// A local step runs to its end: one ended in its middle leaves its lock, and nothing gets past that before the machine
/// starts again.
fn limit_of(args: &[&str]) -> Option<u64> {
    matches!(args.first(), Some(&("fetch" | "push"))).then_some(REMOTE_LIMIT_MS)
}

/// The object name a git answered with.
pub fn as_sha(text: &str) -> Result<String, Failure> {
    let sha = text.trim();
    let whole = sha.len() >= 40 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    if whole { Ok(sha.to_string()) } else { Err(failed("git", format!("git named no object: {text:?}"))) }
}

impl Repo<'_> {
    pub fn call(&self, args: &[&str], env: &Env, stdin: Option<&[u8]>) -> Done {
        #[cfg(test)]
        if let Some(fault) = crate::step_tests::next_fault() {
            let code = match fault {
                crate::step_tests::Fault::Before(code) => code,
                crate::step_tests::Fault::After => {
                    self.start(args, env, stdin);
                    -1
                }
            };
            return Done { code, out: Vec::new(), err: "a planted fault".to_string() };
        }
        #[cfg(test)]
        let _held = crate::worker::tests::hold(args);
        self.start(args, env, stdin)
    }

    fn start(&self, args: &[&str], env: &Env, stdin: Option<&[u8]>) -> Done {
        let limit_ms = limit_of(args);
        let name = format!("git {}", args.first().unwrap_or(&""));
        let args = &[&SETTINGS, args].concat();
        let Ran { ending, stdout, stderr } = self.step.during(&name, || run_program(&Program { program: "git", args, cwd: self.root, env, stdin, limit_ms }));
        let code = match ending {
            Ending::Exited(Some(code)) => code,
            _ => -1,
        };
        let said = [stderr.as_slice(), stdout.as_slice()].map(|bytes| String::from_utf8_lossy(bytes).trim().to_string());
        let said = said.into_iter().find(|text| !text.is_empty() && code != 0).unwrap_or_default();
        let err = if code == -1 { format!("git {} did not finish ({ending:?}) {said}", args.join(" ")) } else { said };
        Done { code, out: stdout, err }
    }

    pub fn run(&self, args: &[&str]) -> Done {
        self.call(args, self.env, None)
    }

    /// The output of a step that must succeed.
    pub fn need_with(&self, args: &[&str], env: &Env, stdin: Option<&[u8]>) -> Result<Done, Failure> {
        let done = self.call(args, env, stdin);
        if done.code == 0 { Ok(done) } else { Err(failed("git", format!("git {} failed ({}): {}", args[0], done.code, done.err))) }
    }

    pub fn need(&self, args: &[&str]) -> Result<String, Failure> {
        self.need_with(args, self.env, None).map(|done| done.text())
    }

    pub fn sha(&self, args: &[&str]) -> Result<String, Failure> {
        as_sha(&self.need(args)?)
    }

    pub fn head(&self) -> Result<String, Failure> {
        self.sha(&["rev-parse", "HEAD"])
    }

    /// How many commits a range holds.
    pub fn count(&self, args: &[&str]) -> Result<u64, Failure> {
        let text = self.need(&[&["rev-list", "--count"], args].concat())?;
        text.trim().parse().map_err(|_| failed("git", format!("git rev-list counted {text:?}")))
    }

    /// The remote and the branch HEAD is pushed to.
    fn upstream(&self) -> Result<(String, String), Failure> {
        let named = self.run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
        let name = match named.code {
            0 => named.text(),
            FATAL => format!("origin/{}", self.need(&["rev-parse", "--abbrev-ref", "HEAD"])?),
            _ => return Err(failed("git", format!("git rev-parse failed: {}", named.err))),
        };
        let split = name.trim().split_once('/').map(|(remote, branch)| (remote.to_string(), branch.to_string()));
        split.ok_or_else(|| failed("git", format!("the branch follows no remote: {name:?}")))
    }

    /// The remote's commit as last fetched, `None` when it has no such branch yet. A failure read as that is caught by
    /// the remote, which takes no push that drops a commit.
    fn remote_tip(&self, remote: &str, branch: &str) -> Result<Option<String>, Failure> {
        let found = self.run(&["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{remote}/{branch}")]);
        match found.code {
            0 => as_sha(&found.text()).map(Some),
            1 => Ok(None),
            _ => Err(failed("git", format!("git rev-parse failed: {}", found.err))),
        }
    }

    /// How many local commits the remote lacked at the last fetch.
    pub fn ahead(&self) -> Result<u64, Failure> {
        let (remote, branch) = self.upstream()?;
        match self.remote_tip(&remote, &branch)? {
            Some(tip) => self.count(&[&format!("{tip}..HEAD")]),
            None => self.count(&["HEAD"]),
        }
    }

    /// True when the remote's commits were taken in first. What is pushed is the commit that was checked, not whatever
    /// HEAD is by then.
    pub fn sync_push(&self) -> Result<bool, Failure> {
        let mut rebased = false;
        let mut refusal = String::new();
        for _ in 0..MAX_PUSH_ATTEMPTS {
            let (remote, branch) = self.upstream()?;
            let fetched = self.run(&["fetch", &remote]);
            if fetched.code != 0 {
                return Err(failed("fetch", fetched.err));
            }
            let mut head = self.head()?;
            if let Some(tip) = self.remote_tip(&remote, &branch)? {
                if self.count(&[&format!("{head}..{tip}")])? > 0 {
                    head = rebase_onto(self, &tip)?;
                    rebased = true;
                }
            }
            let pushed = self.run(&["push", &remote, &format!("{head}:refs/heads/{branch}")]);
            if pushed.code == 0 {
                forget_old_states(self);
                return Ok(rebased);
            }
            refusal = pushed.err;
        }
        Err(failed("push", refusal))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step_tests::{git, machine_env};
    use hook_core::testing::TempDir;

    /// Starts four gits.
    #[test]
    fn a_local_step_runs_to_its_end_and_none_tidies_up() {
        for local in ["add", "commit", "status", "reset", "merge-tree"] {
            assert_eq!(limit_of(&[local, "fetch"]), None, "{local}");
        }
        assert!(limit_of(&["fetch", "origin"]).is_some() && limit_of(&["push", "origin"]).is_some());
        let temp = TempDir::new("sync-settings");
        let (root, env) = (temp.path(""), machine_env(&temp.path("")));
        git(&root, &env, &["init", "-q"]);
        git(&root, &env, &["config", "gc.auto", "1"]);
        let repo = Repo::new(&root, &env);
        let set = ["gc.auto", "maintenance.auto"].map(|name| repo.run(&["config", "--get", name]).text());
        assert_eq!(set, ["0\n", "false\n"]);
    }
}
