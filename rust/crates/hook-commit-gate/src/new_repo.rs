//! A command that makes a temp folder, enters it and makes a repository there, each step only when the one before it
//! succeeded, commits in that repository and in no other. Anything short of that shape is not told: after a `;` the shell
//! may still be in the folder it started in, since a failed `mktemp` leaves the name empty and `cd ""` succeeds in place.

use std::sync::LazyLock;

use kit_shell::shell_segments::segments;
use regex::Regex;

const CHAIN: &str = "&&";
const PIPE: &str = "|";
const SEQUENCE: [&str; 3] = ["start", ";", CHAIN];
const COMMIT: &str = "commit";
/// A function may stand under the name of a command.
const FUNCTION: &str = "()";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static MAKES: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^([A-Za-z_]\w*)=(?:\$\(mktemp -d\)|"\$\(mktemp -d\)")$"#));
static ENTERS: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^cd "\$(?:([A-Za-z_]\w*)|\{([A-Za-z_]\w*)\})"$"#));
static STARTS_REPO: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^git init(?: -q| --quiet| -b [\w./-]+| --initial-branch=[\w./-]+| \.)*$"));
/// What may take the shell to another folder or put another repository in this one, wherever it stands in the text.
static LEAVES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r#"(?i)\b(?:cd|chdir|pushd|popd|eval|source|builtin|command|worktree)\b|(?:^|[\s({"'`])\.\s+\S|\.git\b|^[\s({!]*(?:\w+=\S*\s+)*[$`]"#)
});

/// Where the chain that makes, enters and starts the repository begins among `parts`.
fn beginning(parts: &[(&str, &str)]) -> Option<usize> {
    parts.windows(3).position(|steps| {
        let [(made, after), (entered, joined), (started, chained)] = steps else { return false };
        let name = MAKES.captures(made).map(|found| found[1].to_string());
        let into = ENTERS.captures(entered).and_then(|found| found.get(1).or_else(|| found.get(2)).map(|m| m.as_str().to_string()));
        SEQUENCE.contains(after) && *joined == CHAIN && *chained == CHAIN && name.is_some() && name == into && STARTS_REPO.is_match(started)
    })
}

/// Whether every commit of a Bash command that stands in a folder the line does not name is one of the repository the
/// line itself has just made.
pub fn is_all_in_new_repo(command: &str, shell: &str) -> bool {
    let read = segments(command, shell);
    if shell != "bash" || read.ambiguous() || command.contains(FUNCTION) {
        return false;
    }
    let parts: Vec<(&str, &str)> = read.parts.iter().map(|part| (part.text.trim(), part.after)).collect();
    let Some(from) = beginning(&parts) else { return false };
    let inside = from + 3;
    let end = parts[inside..].iter().position(|(_, after)| ![CHAIN, PIPE].contains(after)).map_or(parts.len(), |at| inside + at);
    let stays = parts[inside..end].iter().all(|(text, _)| !LEAVES.is_match(text));
    let mut beside = parts[..from].iter().chain(&parts[end..]);
    stays && !beside.any(|(text, _)| text.contains(COMMIT))
}

#[cfg(test)]
mod tests {
    use super::is_all_in_new_repo;

    const MADE: &str = "d=$(mktemp -d) && cd \"$d\" && git init -q";

    fn told(command: &str) -> bool {
        is_all_in_new_repo(command, "bash")
    }

    #[test]
    fn a_chain_that_makes_the_repository_tells_where_it_commits() {
        for command in [
            format!("{MADE} && git add -A && git commit -qm s"),
            format!("{MADE} . && mkdir -p a && echo x > a/b && git -c user.name=t commit -qm s | cat && git commit -m t"),
            "ls; X=a.md\nd=\"$(mktemp -d)\" && cd \"${d}\" && git init -b main && git commit -m s; echo done".to_string(),
        ] {
            assert!(told(&command), "{command}");
        }
    }

    #[test]
    fn a_step_that_may_not_have_run_tells_nothing() {
        for command in [
            "d=$(mktemp -d); cd \"$d\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\"; git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git init -q; git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git init -q || git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git init -q & git commit -m s",
            "echo | d=$(mktemp -d) && cd \"$d\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" | cat && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git init -q | cat && git commit -m s; git commit -m t",
            "cd \"$e\"; git commit -m s; d=$(mktemp -d) && cd \"$d\" && git init -q && git commit -m t",
        ] {
            assert!(!told(command), "{command}");
        }
    }

    #[test]
    fn another_folder_or_repository_tells_nothing() {
        for command in [
            "d=$(mktemp -d -p src) && cd \"$d\" && git init -q && git commit -m s",
            "export d=$(mktemp -d) && cd \"$d\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$e\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d/..\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && d=. && cd \"$d\" && git init -q && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git init -q --separate-git-dir=x && git commit -m s",
            "d=$(mktemp -d) && cd \"$d\" && git worktree add . && git commit -m s",
            "cd() { :; }; d=$(mktemp -d) && cd \"$d\" && git init -q && git commit -m s",
        ] {
            assert!(!told(command), "{command}");
        }
        for step in ["cd \"$OLDPWD\"", "(cd \"$R\"", "popd", "eval \"$X\"", ". x.sh", "$X", "A=1 $X", "rm -rf .git", "bash -c 'cd \"$R\"; git commit -m t'"] {
            let command = format!("{MADE} && {step} && git commit -m s");
            assert!(!told(&command), "{command}");
        }
    }

    #[test]
    fn a_powershell_line_tells_nothing() {
        assert!(!is_all_in_new_repo(&format!("{MADE} && git commit -m s"), "powershell"));
    }
}
