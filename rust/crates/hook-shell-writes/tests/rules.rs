//! The two rules of the reading (KIT-T2506): which command may run straight after a wait, and which tree a git call writes.

use hook_shell_writes::rewrites::{read, Disk, Line, Rewrites};
use kit_base::Env;

/// Every folder is there and is the root of its own work tree.
struct Flat;

impl Disk for Flat {
    fn is_dir(&self, _: &str) -> bool {
        true
    }

    fn root_of(&self, path: &str, _: &Env) -> String {
        path.replace('\\', "/")
    }
}

const HERE: &str = if cfg!(windows) { "C:/work/game" } else { "/work/game" };
const OTHER: &str = if cfg!(windows) { "C:/other" } else { "/other" };

fn seen(command: &str) -> Rewrites {
    let env = Env::empty(cfg!(windows));
    read(&Line { command, shell: "bash", cwd: HERE, kit_root: "", env: &env, disk: &Flat })
}

/// Rule 1: a closed list of what cannot discard work; everything else held is sent again after a wait.
#[test]
fn only_the_listed_commands_run_straight_after_a_wait() {
    let runs = [
        "git pull", "git pull origin main", "git pull --ff-only", "git pull --no-rebase --no-edit --quiet", "git merge main",
        "git merge --ff-only main", "git -C . pull", "git submodule update --init", "git submodule update --init --recursive",
        "cargo fmt", "cargo fmt --all", "cargo add serde", "cargo update", "cargo remove serde", "rustfmt src/lib.rs", "taplo fmt",
    ];
    let sent_again = [
        "git pull --rebase", "git pull --autostash", "git pull --reb", "git pull -f", "git pull --force", "git pull --recurse-submodules",
        "git merge --abort", "git merge --ab", "git merge -X theirs main", "git rebase main", "git rebase --skip", "git rebase --ab",
        "git am --skip", "git am p.patch", "git cherry-pick --skip", "git revert abc", "git apply p.patch", "git checkout other",
        "git checkout -f other", "git switch other", "git restore a.rs", "git reset --hard", "git stash", "git clean -fd", "git mv a b",
        "git rm a", "git -c pull.rebase=true pull", "git pull origin main --rebase", "git submodule update",
        "git submodule update --init --force", "git submodule update --init -f",
        "git submodule update --init --remote", "git submodule deinit a", "cargo fix", "cargo clippy --fix", "cargo new a",
        "move-lines a b", "restore-tree a", "land-patch p", "git pull && git checkout a.rs", "bash -c 'git reset --hard'",
    ];
    let mut wrong = Vec::new();
    for (commands, wanted) in [(&runs[..], false), (&sent_again[..], true)] {
        for command in commands {
            let found = seen(command);
            if found.trees.is_empty() || found.discards != wanted {
                wrong.push(format!("{command}: {found:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Rule 2: a tree the line does not surely name is not guessed at.
#[test]
fn a_git_call_holds_the_tree_it_surely_writes_or_none() {
    let under = |folder: &str, below: &str| format!("{folder}/{below}");
    let (other, below_other) = (OTHER.to_string(), under(OTHER, "w"));
    let table: Vec<(String, Vec<String>)> = vec![
        ("git -C ~/x pull".into(), vec![]),
        ("git -C \"$REPO\" pull".into(), vec![]),
        ("git -C `pwd` pull".into(), vec![]),
        (format!("git --git-dir={OTHER}/.git pull"), vec![]),
        (format!("git --git-dir {OTHER}/.git reset --hard"), vec![]),
        (format!("git --git-dir=$G --work-tree={OTHER} pull"), vec![]),
        ("git --work-tree=$W reset --hard".into(), vec![]),
        ("git --work-tree ~/w checkout -- a".into(), vec![]),
        ("cd \"$X\" && git pull".into(), vec![]),
        ("cd \"$X\" && bash -c 'git pull'".into(), vec![]),
        ("cd \"$X\" && bash -c 'cargo fmt'".into(), vec![]),
        ("cd \"$X\" && git -C sub pull".into(), vec![]),
        ("cd \"$X\"; git -C sub pull".into(), vec![]),
        ("cd \"$X\" && git --work-tree=w pull".into(), vec![]),
        ("cd \"$X\" || true; git pull".into(), vec![]),
        (format!("cd \"$X\" && git -C {OTHER} pull"), vec![other.clone()]),
        (format!("git --work-tree={OTHER} checkout -- a"), vec![other.clone()]),
        (format!("git --git-dir={HERE}/.git --work-tree={OTHER} pull"), vec![other.clone()]),
        (format!("git -C {OTHER} --work-tree=w pull"), vec![below_other]),
        (format!("cd {OTHER} && bash -c 'git pull'"), vec![other.clone()]),
        (format!("cd {OTHER} || true; bash -c 'git pull'"), vec![other.clone(), HERE.to_string()]),
    ];
    let mut wrong = Vec::new();
    for (command, mut wanted) in table {
        let found = seen(&command);
        let mut roots: Vec<&str> = found.trees.iter().map(|tree| tree.root.as_str()).collect();
        roots.sort_unstable();
        wanted.sort_unstable();
        if roots != wanted || found.unknown.is_some() != wanted.is_empty() {
            wrong.push(format!("{command}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
