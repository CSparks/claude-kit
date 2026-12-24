//! Where the judges are stricter than the JavaScript: what got through before, and harmless calls that still pass.
//! The command strings are data and are never run.

use kit_base::exec::git_try;
use kit_base::Env;
use kit_store::checkout_holder::{Claim, Holders};
use kit_store::tool_writes::{hash_of, record_tool_write, writer_id};
use kit_store::turn_state::TurnStore;

use super::fed_code_writes::fed_write_trigger;
use super::given_code_writes::given_write_trigger;
use super::inert_command::{is_inert_command, InertCall};
use super::live_writers::Registry;
use super::delete_judge::LiveWriters;
use super::shell_claims::{claimable_paths, Claimable};

const NOW: i64 = 1_798_100_000_000;

fn scratch(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("kit-stricter-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir.to_str().expect("a text path").to_string()
}

fn assert_inert(expected: bool, commands: &[&str]) {
    let root = scratch(if expected { "harmless" } else { "writing" });
    let env = Env::from_process();
    let turns = TurnStore { dir: root.clone(), uid: None, dry_run: true };
    let call = InertCall { root: &root, shell: "bash", hook_cwd: &root, kit_root: &root, env: &env, turns: &turns };
    for command in commands {
        assert_eq!(is_inert_command(command, &call), expected, "{command}");
    }
}

#[test]
fn a_reader_that_writes_or_runs_is_not_harmless() {
    assert_inert(false, &[
        "sort -o src/a.rs in.txt",
        "sort -uo src/a.rs in.txt",
        "sort --output=src/a.rs in.txt",
        "sort --compress-program=./x in.txt",
        "uniq in.txt src/a.rs",
        "uniq -c src/*.rs",
        "tree -o src/a.rs",
        "rg --pre ./x foo",
        "sed -n 'w src/a.rs' in.txt",
        "sed 's/a/b/w src/a.rs' in.txt",
        "sed 's/.*/rm x/e' in.txt",
        "sed -n '1e rm x' in.txt",
        "sed -n '/x/{p;W src/a.rs\n}' in.txt",
        "sed -e p -e 'w src/a.rs' in.txt",
        "sed --expression='w src/a.rs' in.txt",
        "sed -f edit.sed in.txt",
        "sed --file=edit.sed in.txt",
        "sed -nf edit.sed in.txt",
    ]);
}

#[test]
fn an_option_that_is_not_listed_as_read_only_writes() {
    assert_inert(false, &[
        "sort --comp=./x in.txt",
        "sort --out=src/a.rs in.txt",
        "rg --hostname-bin=./x foo",
        "rg --pre=./x foo",
        "rg --pre-glob '*.pdf' --pre ./x foo",
        "uniq --frobnicate in.txt",
        "tree --fromfile -o x",
        "sed --in-p s/a/b/ src/a.rs",
        "sed --unknown p in.txt",
        "sed -k p in.txt",
    ]);
}

#[test]
fn a_value_the_shell_fills_in_may_be_any_option_or_script() {
    assert_inert(false, &[
        "o=-osrc/a.rs; sort $o in.txt",
        "sort $(printf -- '-o src/a.rs') in.txt",
        "rg \"$FLAG\" foo",
        "sed -n $(printf 'w x') in.txt",
        "x='w src/a.rs'; sed -n \"$x\" in.txt",
    ]);
    assert_inert(true, &["sed -n '$p' in.txt", "rg 'foo$' src", "sort 'a$b.txt'"]);
}

#[test]
fn a_sed_script_is_read_to_its_end() {
    assert_inert(false, &[
        "sed 'r head\\\nw src/a.rs' in.txt",
        "sed 'R head\\\ne rm x' in.txt",
        "sed -n --line 5 'w src/a.rs' in.txt",
        "sed -n 'b end w src/a.rs' in.txt",
        "sed -n ':a w src/a.rs' in.txt",
        "sed -n '5' in.txt",
        "sed -n '1{p' in.txt",
        "sed -n 'p}' in.txt",
    ]);
    assert_inert(true, &[
        "sed -n --line-length=5 p in.txt",
        "sed --line 5 -n l in.txt",
        "sed --quiet --regexp-ext p in.txt",
        "sed -n ':a;N;$!ba;s/\\n/ /g;p' in.txt",
        "sed -n '/x/{p;b};p' in.txt",
        "sed 'a\\\ntext w x' in.txt",
        "sed '2r header.txt' in.txt",
    ]);
}

#[test]
fn everyday_sort_uniq_rg_and_tree_calls_stay_harmless() {
    assert_inert(true, &[
        "sort in.txt",
        "sort -rn in.txt",
        "sort -t: -k3,3n /etc/passwd",
        "sort --unique --reverse --key=2 in.txt",
        "uniq -c in.txt",
        "uniq -d --skip-fields 1 in.txt",
        "uniq -5 in.txt",
        "rg -n -i 'fn main' src",
        "rg -c -w foo",
        "rg -A3 -B 3 --glob '!target' --type rust -e x src",
        "rg --files --hidden --no-ignore .",
        "rg -l -F --sort=path --max-count 1 --color never foo",
        "rg --json -U --pcre2 'a\\nb' src",
        "tree -a -I target -L 2",
        "tree -d --noreport --dirsfirst --charset=ascii",
    ]);
}

#[test]
fn readers_that_only_read_stay_harmless() {
    assert_inert(true, &[
        "sort -u -k 2 -t , in.txt | uniq -c",
        "uniq -f 1 in.txt",
        "uniq in.txt > out.log",
        "tree -L 2 src",
        "rg -n foo src",
        "sed -n '1,5p' src/a.rs",
        "sed -n '$p' src/a.rs",
        "sed -n '/fn main/,/^}/p' src/a.rs",
        "sed 's/a/b/g;/x/d' in.txt",
        "sed -E -e 's|w|e|' -e 2q in.txt",
        "sed 'y/abc/xyz/' in.txt",
    ]);
}

#[test]
fn a_case_or_function_line_is_never_harmless() {
    assert_inert(false, &[
        "case $x in a) rm src/a.rs;; esac",
        "case $x in a) echo hi;; esac",
        "case $x\nin a) rm src/a.rs;; esac",
        "function f { rm src/a.rs; }",
        "function f {\n echo hi\n}",
    ]);
    assert_inert(true, &["for f\nin a b; do echo hi; done", "for f in a b; do cat x.txt; done"]);
}

#[test]
fn a_reader_word_that_is_not_plain_gets_no_verdict() {
    assert_inert(false, &[
        "sort \\-o src/a.rs in.txt",
        "sort -\\o src/a.rs in.txt",
        "sort '-'o src/a.rs in.txt",
        "sort \"\"-o src/a.rs in.txt",
        "uniq '' src/a.rs",
        "sort {-o,src/a.rs} in.txt",
        "sort *.txt",
        "sort $f",
        "rg foo src/$f",
        "cat \"$f\"",
        "uniq \"a b\"c src/a.rs",
        "sed -n -- \"$x\" in.txt",
        "sed \"src/$x\" in.txt",
        "awk \"$prog\" in.txt",
        "sort -k -o in.txt",
        "rg -e -x src",
        "sed -e -n p in.txt",
    ]);
    assert_inert(true, &[
        "rg foo src/*.rs",
        "rg 'a\\.b' src",
        "sort -- $f",
        "sort \"src/$f\"",
        "cat src/*.rs",
        "sed -n 1p src/*.rs",
        "grep -c \"fn main\" src/a.rs",
        "awk '{print $1}' in.txt",
        "[ -f src/a.rs ]",
        "ls -la 2>&1",
        "cat <<'EOF'\n$x *\nEOF",
    ]);
}

#[test]
fn an_interpreter_option_the_check_does_not_know_refuses() {
    let is_source = |path: &str| path.ends_with(".rs");
    let why = |command: &str| fed_write_trigger(command, "bash", &is_source);
    for command in ["python -Z x.py", "echo 'x' | node --mystery", "node -pe1 x", "perl -Zpe 1 f", "bash -c 'python -zc 1'"] {
        assert_eq!(why(command), "fed code goes to an interpreter option the check does not know", "{command}");
    }
    for command in [
        "python -u -B -E -s script.py",
        "python -uBEs script.py",
        "python3 -x -q -c 'print(1)' -Z",
        "py -3 script.py",
        "python -W ignore -m pytest -x",
        "perl -w -n -l -e 'print' f",
        "perl -wnle 'print' f",
        "perl -pi.bak -I lib script.pl",
        "node --max-old-space-size=4096 --test tests/a.mjs",
        "node -r ./x.js -e 1 --no-warnings",
        "node --check a.js",
    ] {
        assert_eq!(why(command), "", "{command}");
    }
    assert_eq!(why("perl -v"), "");
    let given = |command: &str| given_write_trigger(command, "bash", &is_source);
    for flags in ["-lne", "-le", "-0777ne", "-l012e", "-0x1FFne"] {
        let command = format!("perl {flags} 'unlink \"src/a.rs\"'");
        assert!(!given(&command).is_empty(), "{command}");
    }
    assert!(!given("python -x -c 'open(\"src/a.rs\",\"w\")'").is_empty());
    assert!(!given("python -xc'open(\"src/a.rs\",\"w\")'").is_empty());
}

#[test]
fn handed_code_is_judged_however_it_is_attached() {
    let is_source = |path: &str| path.ends_with(".rs");
    let why = |command: &str| given_write_trigger(command, "bash", &is_source);
    let joined = "given code calls a method whose name it joins as it runs";
    assert_eq!(why("node -e \"fs['write'+'FileSync']('src/a.rs','x')\""), joined);
    assert_eq!(why("python - <<'E'\ngetattr(os, 're'+'move')('src/a.rs')\nE"), joined);
    for command in [
        "python -c'open(\"src/a.rs\",\"w\")'",
        "python3 -Bc'open(\"src/a.rs\",\"w\")'",
        "node --eval=\"require('fs').writeFileSync('src/a.rs','x')\"",
        "node --print=\"require('fs').writeFileSync('src/a.rs','x')\"",
        "perl -e'unlink \"src/a.rs\"'",
    ] {
        assert!(!why(command).is_empty(), "{command}");
    }
    for command in [
        "python -c'print(1)'",
        "python -mjson.tool out.json",
        "node --print=1+1",
        "node -e \"console.log(a['b'](1))\"",
        "perl -ne'print if /x/' log.txt",
    ] {
        assert_eq!(why(command), "", "{command}");
    }
}

#[test]
fn a_record_under_the_other_line_ending_names_its_live_writer() {
    let dir = scratch("endings");
    let env = Env::from_process();
    assert!(git_try(&["init", "-q"], &dir, &env).ok);
    std::fs::write(format!("{dir}/a.rs"), "a\r\nb\r\n").expect("the file");
    let turns = TurnStore { dir: scratch("endings-turns"), uid: None, dry_run: false };
    let holders = Holders { dir: scratch("endings-holders") };
    let other = writer_id("other", "a1");
    let claim = Claim { tree: &dir, session: "other", agent: "a1", rel: "else.rs", now_ms: NOW, ..Claim::default() };
    holders.claim_file(&claim);
    let nobody = |_: &str, _: &str, _: &str| false;
    let registry = Registry { holders: &holders, turns: &turns, env: &env, now_ms: NOW, authored_by_other: &nobody };
    let named = || registry.file_holders(&dir, "a.rs", &writer_id("me", "")).expect("read").len();
    record_tool_write(&turns, &dir, "a.rs", &hash_of(b"other text\n"), NOW, &other, false);
    assert_eq!(named(), 0);
    record_tool_write(&turns, &dir, "a.rs", &hash_of(b"a\nb\n"), NOW, &other, false);
    assert_eq!(named(), 1);
}

fn claim_folder(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        if path.is_dir() { claim_folder(&path) } else { Some(dir.to_path_buf()) }
    })
}

#[test]
fn an_unreadable_claim_leaves_nothing_to_claim() {
    let tree = scratch("claims-tree");
    let env = Env::from_process();
    let holders = Holders { dir: scratch("claims-holders") };
    holders.claim_file(&Claim { tree: &tree, session: "other", rel: "held.rs", now_ms: NOW, ..Claim::default() });
    let paths = ["free.rs".to_string(), "held.rs".to_string()];
    let call = Claimable {
        holders: &holders,
        tree: &tree,
        session: "me",
        agent: "",
        paths: &paths,
        moves: &[],
        now_ms: NOW,
        env: &env,
    };
    assert_eq!(claimable_paths(&call), ["free.rs"]);
    let folder = claim_folder(std::path::Path::new(&holders.dir)).expect("the claim's folder");
    std::fs::write(folder.join("torn.json"), "{").expect("a torn entry");
    assert!(claimable_paths(&call).is_empty());
}
