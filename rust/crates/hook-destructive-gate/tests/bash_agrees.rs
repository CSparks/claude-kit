//! Generated lines, run by bash itself: each `git reset --hard` bash runs is found in the folder it ran in, or its line is
//! refused. In the shell that runs them `git` is a function that notes its words and its folder, and no program is on the
//! path. `KIT_BASH_CASES` and `KIT_BASH_SEED` ask for more lines or others.

use std::collections::HashSet;
use std::process::Stdio;

use hook_core::testing::TempDir;
use hook_destructive_gate::list::{hidden, listed};
use kit_base::start::hidden as program;
use kit_base::Env;

const DENIED: &str = "git reset --hard";
/// For each seed.
const LINES: usize = 600;
const SHELLS: usize = 4;
const SEEDS: [u64; 3] = [7, 11, 101];

/// A variable with nothing in it, as a piece.
const VARIABLE: &str = "$y ";

const PIECES: &[&str] = &[
    DENIED, DENIED, DENIED, DENIED, "git", "reset", "--hard", "echo", ":", "a", "E", " ", " ", " ", " ", "\n", "\n", "\t", "\r", "\u{a0}", "\u{b}", ";",
    "&&", "||", "|", "&", "(", ")", "$(", "$(", "`", "`", "{ ", "; }", "'", "'", "\"", "\"", "\\", "\\\n", "#", " #", "$'", "$\"", "${x:-", "${x+", VARIABLE, "! ", "cd missing",
    "${a%", "}", "}", "{git,reset}", "git {reset,--hard}", "git reset --{soft,hard}", "git reset \"--\"{\"soft\",hard}", "git 're'{'set',\"a b\"} --hard","{1..3}","$((", "))", "((", "<<E", "<<-E", "<<'E'", "\nE\n", "\n\tE\n", "<<<", "<", ">f", ">&2", "case a in a) ", ";; esac",
    "if :; then ", "; fi", "for f in a; do ", "; done", "f() ", "cd inner", "cd ../other", "[[ a ", " ]]",
];

type Construct = fn(&str) -> String;

const CONSTRUCTS: &[Construct] = &[
    |c| format!("! cd missing && {c}"),
    |c| format!("if cd ../repo && {c}\nthen :; fi"),
    |c| format!("pushd ../other && popd && {c}"),
    |c| format!("case a in\n  b) :;;\n  a) {c}\n  ;;\nesac"),
    |c| format!("case ${{x:-'a'}} in *) {c};; esac"),
    |c| format!("if {c}\nthen :; fi"),
    |c| format!("if :; then {c}\nfi"),
    |c| format!("for f in a; do {c}\ndone"),
    |c| format!("{{ {c}\n}}"),
    |c| format!("({c}\n)#'\n"),
    |c| format!("f() {{\n{c}\n}}; f"),
    |c| format!("x=$({c}\n)"),
    |c| format!("echo \"it's $({c}\n)\""),
    |c| format!("echo `{}`", c.replace('\\', "\\\\").replace('`', "\\`")),
    |c| format!("cat <<E\nit's\nE\n{c}"),
    |c| format!("cat <<'E'\ncd ../other\nE\n{c}"),
    |c| format!("cat <<E\nit's $({c}\n)\nE"),
    |c| format!("echo $'it\\'s \\x27'; {c}"),
    |c| format!("echo \"${{x:-$({c}\n)}}\""),
    |c| format!("echo \"${{x%\"$y\"}}\" ${{z:-'a'}}; {c}"),
    |c| format!("cd inner; {c}"),
    |c| format!("cd ../other && v=$(:) && {c}"),
    |c| format!("cd inner && echo \"$(cd ..; {c}\n)\""),
    |c| format!("(cd inner); {c}"),
    |c| format!("${{x:-}} {c}"),
    |c| format!("${{x+echo}} {c}"),
    |c| format!("echo \"$\\\n({c}\n)\""),
    |c| format!("cat <<E\n$\\\n({c}\n)\nE"),
    |c| format!("${{x%\"$y\"}} {c}"),
    |c| format!(">f a=1 $y {c}"),
    |c| format!("echo $(( $({c}\n) + 1 ))"),
];

/// The simple command `line` ends in, as far as its text tells.
fn last_command(line: &str) -> &str {
    line.rsplit(['\n', ';', '|', '&', '(', ')', '`', '"', '\'']).next().unwrap_or("")
}

/// `line` without the variables in or behind the words of a `git`, and with a `;` before a `$(` or `${` that completes
/// those words: what such a word holds is not known, and the check says so of itself.
fn without_held_arguments(line: &str) -> String {
    let mut out = String::new();
    for (at, part) in line.split(VARIABLE).enumerate() {
        if at > 0 && !last_command(&out).contains("git") {
            out.push_str(VARIABLE);
        }
        for part in part.split_inclusive('$') {
            let command = last_command(&out).trim_end_matches('$');
            if out.ends_with('$') && part.starts_with(['(', '{']) && command.contains("git") && !command.ends_with("--hard ") {
                out.insert(out.len() - 1, ';');
            }
            out.push_str(part);
        }
    }
    out
}

struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most
    }

    /// Constructs in each other with up to three pieces thrown in, or pieces alone.
    fn line(&mut self) -> String {
        if self.below(3) == 0 {
            return (0..3 + self.below(10)).map(|_| PIECES[self.below(PIECES.len())]).collect();
        }
        let mut line = DENIED.to_string();
        for _ in 0..1 + self.below(3) {
            line = CONSTRUCTS[self.below(CONSTRUCTS.len())](&line);
        }
        for _ in 0..self.below(4) {
            let places: Vec<usize> = line.char_indices().map(|(at, _)| at).collect();
            line.insert_str(places[self.below(places.len())], PIECES[self.below(PIECES.len())]);
        }
        line
    }
}

/// Stands between the words of a noted `git`.
const APART: char = '\u{1f}';

const RUNNER: &str = r#"
PATH=/nowhere
FUNCNEST=20
KIT_ROOT=$PWD
git() { local IFS=$'\037'; local words="$*"; printf '%s\t%s\t%s\n' "$KIT_CASE" "${PWD#"$KIT_ROOT"}" "${words//$'\n'/?}" >>"$KIT_ROOT/$KIT_OUT"; return 1; }
for KIT_CASE in "$KIT_ROOT/$KIT_LINES"/*; do
  KIT_CASE=${KIT_CASE##*/}
  ( cd "$KIT_ROOT/repo"; . "$KIT_ROOT/$KIT_LINES/$KIT_CASE"; wait ) </dev/null >/dev/null 2>&1
done
"#;

/// What bash runs of each line: its number, the folder below the test's own, and the words behind `git`.
fn run_by_bash(temp: &TempDir, bash: &str, lines: &[String]) -> Vec<(usize, String, String)> {
    for (number, line) in lines.iter().enumerate() {
        temp.write(&format!("lines{}/{number:06}", number % SHELLS), line);
    }
    let shells: Vec<_> = (0..SHELLS)
        .map(|shell| {
            let mut run = program(bash);
            run.args(["--norc", "--noprofile", "-c", RUNNER]).current_dir(temp.path(""));
            run.env("KIT_LINES", format!("lines{shell}")).env("KIT_OUT", format!("ran{shell}"));
            run.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("bash")
        })
        .collect();
    for mut shell in shells {
        shell.wait().expect("bash ends");
    }
    let noted: String = (0..SHELLS).filter_map(|shell| std::fs::read_to_string(temp.path(&format!("ran{shell}"))).ok()).collect();
    let read = |note: &str| {
        let mut parts = note.splitn(3, '\t');
        Some((parts.next()?.parse().ok()?, parts.next()?.to_string(), parts.next()?.to_string()))
    };
    noted.lines().filter_map(read).collect()
}

/// The bash of Git for Windows, for the one on the path may be the one of WSL.
fn git_bash() -> String {
    if !cfg!(windows) {
        return "bash".to_string();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<_> = std::env::split_paths(&path).filter(|dir| dir.join("git.exe").exists()).collect();
    let bash = folders.iter().flat_map(|dir| dir.ancestors()).map(|root| root.join("usr/bin/bash.exe")).find(|bash| bash.exists());
    bash.expect("the bash of Git").to_string_lossy().into_owned()
}

fn asked(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

#[test]
fn what_bash_runs_of_a_generated_line_is_found_where_it_runs_or_refused() {
    let env = Env::from_process();
    let bash = git_bash();
    let temp = TempDir::new("bash-agrees");
    for file in ["repo/a", "repo/inner/a", "other/a"] {
        temp.write(file, "a\n");
    }
    let seeds = asked("KIT_BASH_SEED").map_or(SEEDS.to_vec(), |seed| vec![seed]);
    let count = asked("KIT_BASH_CASES").map_or(LINES, |count| count as usize);
    let of_seed = |seed: u64| {
        let mut random = Random(seed);
        (0..count).map(move |_| without_held_arguments(&random.line()))
    };
    let lines: Vec<String> = seeds.into_iter().flat_map(of_seed).collect();

    let plain = |path: &str| path.replace('\\', "/").to_lowercase();
    let root = plain(&temp.path(""));
    let (mut ran, mut refused, mut missed) = (HashSet::new(), HashSet::new(), Vec::new());
    for (number, folder, words) in run_by_bash(&temp, &bash, &lines) {
        let words: Vec<&str> = words.split(APART).collect();
        if words.first() != Some(&"reset") || !words.contains(&"--hard") || !ran.insert((number, folder.clone())) {
            continue;
        }
        let line = &lines[number];
        let at = plain(&format!("{}{folder}", root.trim_end_matches('/')));
        if hidden(line, "Bash").is_some() {
            refused.insert(number);
        } else if !listed(line, "Bash", &temp.path("repo"), &env).iter().any(|found| found.dir.as_deref().is_none_or(|dir| plain(dir) == at)) {
            missed.push(format!("in {folder}: {line:?}"));
        }
    }
    println!("{} lines, {} runs, {} lines refused, {} missed", lines.len(), ran.len(), refused.len(), missed.len());
    missed.sort_by_key(String::len);
    assert!(missed.is_empty(), "{} missed:\n{}", missed.len(), missed.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(ran.len() > lines.len() / 5 && refused.len() * 2 < ran.len(), "{} runs, {} refused", ran.len(), refused.len());
}
