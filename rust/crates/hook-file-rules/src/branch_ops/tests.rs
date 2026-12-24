use super::*;

/// The verdict on `git <line>` in a repo with local branches `main`, `feature`, `master` and `origin/remote-only`.
fn verdict(line: &str) -> Verdict {
    let lookups = Lookups {
        is_branch: &|name| matches!(name, "main" | "master" | "feature"),
        is_remote_only: &|name| name == "remote-only",
        is_default: &|name| matches!(name, "main" | "master"),
    };
    classify_git_segment(&tokenize(line, "bash"), &lookups)
}

fn refused(lines: &[&str]) {
    for line in lines {
        assert_ne!(verdict(line), Verdict::Allowed, "git {line}");
    }
}

fn allowed(lines: &[&str]) {
    for line in lines {
        assert_eq!(verdict(line), Verdict::Allowed, "git {line}");
    }
}

#[test]
fn a_second_branch_or_checkout_is_refused() {
    refused(&[
        "switch feature", "switch -c new", "switch --create new", "switch -C main", "switch --orphan x", "switch -t origin/x",
        "switch -", "checkout -b new", "checkout -B new", "checkout --orphan x", "checkout feature", "branch new",
        "branch new origin/main", "branch -m old new", "branch -c a b", "branch --copy a b", "branch -f new", "worktree add ../w",
        "-C /repo checkout -b new", "-c a.b=c switch feature",
    ]);
}

#[test]
fn the_way_back_listing_and_file_restores_pass() {
    allowed(&[
        "switch main", "switch master", "switch -h", "switch", "checkout main", "checkout -- a.rs", "checkout feature -- a.rs",
        "checkout HEAD~1 -- src", "checkout src/a.rs", "checkout .", "checkout -f main", "branch", "branch -d old",
        "branch -D old", "branch --list 'f*'", "branch -a", "branch --show-current", "branch -u origin/main", "branch -vv",
        "worktree list", "worktree prune", "worktree remove x", "status", "log --oneline", "stash", "stash pop", "clone",
    ]);
}

#[test]
fn the_shapes_the_javascript_lets_through_are_refused() {
    refused(&[
        "checkout -t origin/x", "checkout --track origin/x", "checkout --track=direct origin/x", "checkout -bnew",
        "checkout -qb new", "checkout --orphan=x", "checkout -b new --", "checkout feature --", "checkout remote-only",
        "stash branch new", "stash branch new stash@{1}",
    ]);
}

#[test]
fn harmless_text_of_the_refused_shapes_passes() {
    allowed(&[
        "checkout main --", "checkout -- -b", "checkout remote-only -- a.rs", "checkout -q main", "checkout -f -- x",
        "stash push -m branch", "stash list", "checkout --theirs a.rs",
    ]);
}

#[test]
fn a_clone_is_handed_back_with_its_operands() {
    let clone = |src: &str, dest: &str| Verdict::Clone { src: src.into(), dest: dest.into() };
    assert_eq!(verdict("clone --depth 1 -b main https://x/y.git dest"), clone("https://x/y.git", "dest"));
    assert_eq!(verdict("clone -- src"), clone("src", ""));
    assert_eq!(verdict("checkout -b new"), Verdict::Flip("git checkout -b new".into()));
    assert_eq!(verdict("checkout feature"), Verdict::Flip("git checkout feature".into()));
}
