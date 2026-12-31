use super::is_unwritten;

fn passed(commands: &[&'static str], shell: &str) -> Vec<&'static str> {
    commands.iter().copied().filter(|command| !is_unwritten(command, shell)).collect()
}

#[test]
fn a_folder_not_written_out_is_refused_wherever_the_call_stands() {
    let commands = [
        "git -C $R commit -m x",
        "git -C \"$R\" add a",
        "git -C \"${R:-a b}\" stage a",
        "git -C a -C $R commit",
        // One word, whatever stands inside it.
        "git -C $(pwd) commit",
        "git -C $( pwd ) commit",
        "git -C $(git rev-parse --show-toplevel) commit",
        "git -C \"$(git rev-parse --show-toplevel)\" commit",
        "git -C $(cd x; pwd) commit",
        "git -C \"$(cd \"a b\" && pwd)\" commit",
        "git -C $(echo ')' '(') commit",
        "git -C `cd x; pwd` commit",
        "git -C \"`pwd`\" commit",
        "echo '$(' && git -C $(pwd) commit",
        "(cd x; git -C $(cd y; pwd) commit)",
        "X=$(git -C $R commit -m x)",
        "X=\"$(git -C $R commit -m x)\"",
        // What the shell expands without a `$`.
        "git -C ~/a commit",
        "git -C rep* commit",
        "git -C rep? commit",
        "git -C 're'p* commit",
        "git -C 'a'$R'b' commit",
        "git -C [r]epo commit",
        "git -C {a,b} commit",
        "git -C @(a|b) commit",
        // Words another reading of the line would cut elsewhere.
        "git -C my\\ repo commit",
        "git -C \\\n $R commit",
        "git -c a=$(echo b c) -C $R commit",
        "\"git\" \"-C\" $R \"commit\"",
        "git.exe -C $R com\\mit",
        "true # don't\ngit -C $R commit",
        "bash -c \"git -C '$R' commit\"",
        "bash -c 'git -C $R commit'",
    ];
    assert_eq!(passed(&commands, "bash"), [""; 0]);
    let power = ["git -C $R commit", "git -C (Get-Location) commit", "git -C (Join-Path a b) commit", "git -C \"$R\" add a", "git -C `\n $R commit"];
    assert_eq!(passed(&power, "powershell"), [""; 0]);
}

#[test]
fn a_repository_named_past_the_folder_option_is_refused_whatever_the_value() {
    let commands = [
        "git --git-dir=a/.git commit",
        "git --git-dir 'a/.git' add b",
        "git --work-tree=a stage b",
        "git --no-pager --work-tree a commit",
        "{ git --git-dir=a/.git commit; }",
        "GIT_DIR=a/.git git commit",
        "GIT_WORK_TREE='a' git add b",
        "X=1 GIT_DIR=a/.git git commit",
        "env GIT_DIR=a/.git git commit",
        "export GIT_DIR=a/.git; git commit",
        "(GIT_DIR=a/.git git commit)",
    ];
    assert_eq!(passed(&commands, "bash"), [""; 0]);
    assert_eq!(passed(&["$env:GIT_DIR = 'a/.git'; git commit", "$env:GIT_WORK_TREE='a'; git add b"], "powershell"), [""; 0]);
}

/// The raw line is read once more, so that no reading of its commands lets one by.
#[test]
fn a_line_that_acts_and_names_an_unwritten_folder_is_refused_whatever_stands_round_the_git() {
    let commands = [
        "f() {git -C $R commit; }",
        "[git -C \"$R\" add a]",
        "ls | xargs -I{} git -C {} commit -m x",
        "ls | xargs -I % git -C % commit -m x",
        "git -C $R status && git commit -m x",
        "git -C 'a $b' commit",
        "git -C 'a\\ b' commit",
        "git -C \"a\\\" commit",
        // A text that quotes such a call is refused with it: `-F <file>` carries it.
        "git commit -m 'as git -C $R commit does'",
        "git commit -F - <<'EOF'\ngit -C $R commit\nEOF",
    ];
    assert_eq!(passed(&commands, "bash"), [""; 0]);
    assert_eq!(passed(&["& {git -C $R commit}", "& { git -C $R commit }", "1..2 | % {git -C $_ add a}"], "powershell"), [""; 0]);
}

#[test]
fn a_literal_folder_and_a_call_that_does_not_act_are_left_alone() {
    let commands = [
        "git commit -am x",
        "git -C a commit -m \"$(date)\"",
        "git -C 'a b' commit",
        "git -C 'D:\\a b\\c' commit",
        "git -C \"C:/Program Files (x86)/a\" commit",
        "git -C D:/a/b add \"$F\"",
        "git commit -C $SHA",
        "git -C $R status",
        "git -C \"$R\" log --oneline -- a",
        "git -C $R remote add origin x",
        "tar -C $D -xf a && git commit -m x",
        "git commit -m \"read GIT_DIR=a too\"",
        "git commit -m \"$(cat <<'EOF'\ndon't (use\ngit -C a commit\nEOF\n)\"",
    ];
    let refused: Vec<&str> = commands.into_iter().filter(|command| is_unwritten(command, "bash")).collect();
    assert_eq!(refused, [""; 0]);
    assert!(!is_unwritten("git -C D:\\a\\b commit -m $m", "powershell"));
}

#[test]
fn many_brackets_are_read_to_the_end() {
    assert!(!is_unwritten(&format!("git -C a commit {}", "(".repeat(10_000)), "bash"));
}
