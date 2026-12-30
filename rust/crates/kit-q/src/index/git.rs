//! One git program per question, asked of a folder.

use kit_base::runner::Ran;
use kit_base::{repo_git, Env};

/// `git <args>` at the top of the repository that holds `dir`, with `input` to read. It is not started where no repository of
/// a local drive holds the folder.
pub fn run(dir: &str, args: &[&str], input: Option<&[u8]>, limit_ms: Option<u64>, env: &Env) -> Ran {
    repo_git::run(dir, args, input, limit_ms, env, &[]).unwrap_or_else(Ran::from)
}

/// What git wrote, `None` when it failed.
pub fn output(dir: &str, args: &[&str], input: Option<&[u8]>, env: &Env) -> Option<Vec<u8>> {
    let ran = run(dir, args, input, None, env);
    ran.succeeded().then_some(ran.stdout)
}

pub fn output_text(dir: &str, args: &[&str], env: &Env) -> Option<String> {
    output(dir, args, None, env).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// What `git ls-files -t <flags>` lists of the folder `dir`, each file by its tag and its path relative to the folder.
/// `None` when git does not answer.
pub fn ls_files(dir: &str, flags: &[&str], env: &Env) -> Option<Vec<(char, String)>> {
    let below = repo_git::place_of(dir).ok()?.below;
    let within = if below.is_empty() { String::new() } else { format!("{below}/") };
    let mut args = [&["--literal-pathspecs", "ls-files", "-t", "-z"], flags].concat();
    if !below.is_empty() {
        args.extend(["--", &below]);
    }
    let listed = output_text(dir, &args, env)?;
    // Each entry is a tag, a space and the path.
    let entry = |entry: &str| {
        let (tag, path) = entry.split_once(' ')?;
        Some((tag.chars().next()?, path.strip_prefix(&within)?.to_string()))
    };
    Some(listed.split('\0').filter_map(entry).collect())
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;

    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::runner::Ending;

    const FAR: &str = "//kit-no-such-host.invalid/share";

    #[test]
    fn git_is_not_started_where_it_would_ask_another_machine() {
        let dir = TempDir::new("q-git-far");
        dir.write("pointed/.git", &format!("gitdir: {FAR}/git\n"));
        dir.write("pointed/nested/.git/empty", "");
        // A bare layout a repo can hold as plain files.
        dir.write("bare/HEAD", "ref: refs/heads/main\n");
        dir.write("bare/commondir", &format!("{FAR}/git\n"));
        dir.write("bare/objects/x", "");
        dir.write("bare/refs/x", "");
        let env = Env::from_process();
        for place in [dir.path("pointed"), dir.path("pointed/nested"), dir.path("bare"), dir.path("bare/refs"), FAR.to_string()] {
            assert!(matches!(run(&place, &["status"], None, None, &env).ending, Ending::NotStarted(ErrorKind::PermissionDenied)), "{place}");
        }
        assert_eq!(env.starts(), 0);
    }

    #[test]
    fn a_project_below_the_top_of_its_repo_is_listed_by_its_own_paths() {
        let dir = TempDir::new("q-git-below");
        dir.write("repo/games/[one]/src/a.rs", "x\n");
        dir.write("repo/games/[one]/new.rs", "x\n");
        dir.write("repo/games/o/other.rs", "x\n");
        let top = dir.path("repo");
        for args in [&["init", "-q"] as &[&str], &["add", ":(literal)games/[one]/src"]] {
            assert!(std::process::Command::new("git").args(args).current_dir(&top).status().unwrap().success());
        }
        let list = |place: &str| {
            let mut files = ls_files(&dir.path(place), &["-co", "--exclude-standard"], &Env::from_process()).unwrap();
            files.sort();
            files
        };
        assert_eq!(list("repo/games/[one]"), [('?', "new.rs".to_string()), ('H', "src/a.rs".to_string())]);
        assert_eq!(list("repo").len(), 3);
    }
}
