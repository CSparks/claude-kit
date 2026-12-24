//! Inputs that once got past the target readers, each with harmless text of the same shape. Command strings are data.

use kit_base::Env;
use kit_shell::hits::scan_types::{Hit, ScanContext, ScanOptions, ScanPolicy};
use kit_shell::inert::kit_led::KitCall;
use kit_shell::inert::shell_variables::Values;
use kit_shell::shell_segments::segments;
use kit_shell::targets::git_discards::{discards_blind, git_discard};
use kit_shell::targets::printer_substitutions::{heredoc_substitutions, substitution_bodies};
use kit_shell::targets::redirect_targets::redirect_targets;
use kit_shell::targets::{code_fed_hits::UNREAD_PATH, patch_apply};
use kit_store::turn_state::TurnStore;
use serde_json::{json, Value};

/// Accepts Rust source files and reads no script of its own.
struct Sources;

impl ScanPolicy for Sources {
    fn hit(&self, path: &str) -> Option<Hit> {
        path.ends_with(".rs").then(|| json!({ "path": path }))
    }
    fn code_hit(&self, _code: &str) -> Vec<Hit> {
        Vec::new()
    }
}

/// A fresh folder holding the patch files the cases name.
fn folder(name: &str) -> String {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(dir.join("sub")).expect("a test folder");
    let diff = |file: &str| format!("--- a/{file}\n+++ b/{file}\n@@ -1 +1 @@\n-a\n+b\n");
    let write = |file: &str, text: String| std::fs::write(dir.join(file), text).expect("a test file");
    write("code.diff", diff("src/lib.rs"));
    write("sub/inner.diff", diff("src/inner.rs"));
    write("notes.diff", diff("notes.md"));
    write("spaced.diff", "--- a/my file.rs\t2020-01-01\n+++ b/my file.rs\t2020-01-01\n@@ -1 +1 @@\n".into());
    write("quoted.diff", "diff --git \"a/q\\tb.rs\" \"b/q\\tb.rs\"\nold mode 100644\nnew mode 100755\n".into());
    write(
        "git.patch",
        "diff --git a/src/lib.rs b/src/lib.rs\nindex 1111111..2222222 100644\n--- a/src/lib.rs\n+++ b/src/lib.rs\n\
         @@ -1,2 +1,2 @@ fn main() {\n context\n-a\n+b\n\\ No newline at end of file\n"
            .into(),
    );
    write(
        "moved.patch",
        "diff --git a/notes.md b/notes.md\nsimilarity index 100%\nrename from notes.md\nrename to src/new.rs\n".into(),
    );
    write("index.patch", format!("Index: src/lib.rs\n{}", diff("notes.md")));
    write("context.patch", format!("{}*** src/lib.rs\n--- src/lib.rs\n", diff("notes.md")));
    write("ed.patch", format!("{}1,2c3\n", diff("notes.md")));
    write("short.patch", "--- a/notes.md\n+++ b/notes.md\n@@ -1,5 +1,5 @@\n x\n".into());
    write("nameless.diff", "@@ -1 +1 @@\n-a\n+b\n".into());
    write("badquote.diff", "+++ \"b/x.rs\n".into());
    dir.to_string_lossy().into_owned()
}

fn patched(command: &str, cwd: &str) -> Vec<String> {
    let env = Env::from_process();
    let turns = TurnStore { dir: env!("CARGO_TARGET_TMPDIR").to_string(), uid: None, dry_run: true };
    let call = KitCall { cwd, kit_root: cwd, env: &env, turns: &turns };
    let parts = segments(command, "bash");
    let ctx = ScanContext {
        options: ScanOptions::new(&Sources, &call, "bash"),
        start_dir: cwd.to_string(),
        parts: &parts,
        raw: command,
        at: 0,
        vars: Values::new(),
        leaders: Values::new(),
        functions: Default::default(),
        touch_place_known: false,
        depth: 0,
    };
    let hits = patch_apply::patch_apply_hits(command, &ctx);
    hits.iter().map(|h| h["path"].as_str().unwrap_or_default().to_string()).collect()
}

fn redirects(command: &str) -> Vec<String> {
    redirect_targets(command, false, "bash")
}

#[test]
fn a_clobber_or_both_streams_redirect_names_its_file() {
    for command in ["echo x >|a.rs", "echo x >| a.rs", "echo x >&a.rs", "echo x >& a.rs", "echo x >>|a.rs"] {
        assert!(redirects(command).contains(&"a.rs".to_string()), "{command}");
    }
    for harmless in ["make 2>&1", "echo x >&2", "exec 3>&-", "exec >&3- ", "a >& 2 | b"] {
        assert!(redirects(harmless).is_empty(), "{harmless}");
    }
}

#[test]
fn the_word_behind_a_duplication_is_read_whole() {
    assert_eq!(redirects("echo x >&2\"x.rs\""), ["2x.rs"]);
    assert!(redirects(r"echo $'it\'s' >x.rs").contains(&"x.rs".to_string()));
    assert!(redirect_targets(r"echo $'it\'s' >x.rs", true, "bash").contains(&"x.rs".to_string()));
    for harmless in ["echo x >&\"2\"", "bash -c \"make 2>&1\"", "(make 2>&1); ls"] {
        assert!(redirects(harmless).is_empty(), "{harmless}");
    }
}

#[test]
fn a_bare_arrow_redirects_and_a_quoted_one_does_not() {
    assert_eq!(redirects("echo a=>x.rs"), ["x.rs"]);
    assert_eq!(redirects("echo a ->x.rs"), ["x.rs"]);
    for harmless in ["grep '=>' src", "git commit -m \"a -> b.rs\"", "node -e 'items.map(x => x.rs)'"] {
        assert!(redirects(harmless).is_empty(), "{harmless}");
    }
}

#[test]
fn only_the_accepted_patch_options_are_read() {
    let dir = folder("patch-options");
    for command in ["patch -p1 -icode.diff", "patch -p1 --input=code.diff", "patch -Np1 -i code.diff"] {
        assert_eq!(patched(command, &dir), ["src/lib.rs"], "{command}");
    }
    assert_eq!(patched("patch -oout.rs notes.txt fix.diff", &dir), ["out.rs"]);
    for command in [
        "patch --inp code.diff -p1",
        "patch --frobnicate -p1 -i notes.diff",
        "git apply --frobnicate notes.diff",
        "git apply --stat --app notes.diff",
        "git apply --che notes.diff",
        "git apply --check --no-apply notes.diff",
        "patch -p1 --dry -i notes.diff",
    ] {
        assert_eq!(patched(command, &dir), [UNREAD_PATH], "{command}");
    }
    for harmless in [
        "patch -p1 -inotes.diff",
        "git apply --whitespace=nowarn -v notes.diff",
        "git apply --stat x.diff",
        "patch -p1 --dry-run -i x.diff",
        "git apply git.patch --check",
        "git am --continue",
    ] {
        assert!(patched(harmless, &dir).is_empty(), "{harmless}");
    }
}

#[test]
fn a_patch_file_is_read_where_the_tool_opens_it() {
    let dir = folder("patch-folders");
    assert_eq!(patched("git -C sub apply inner.diff", &dir), ["sub/src/inner.rs"]);
    assert_eq!(patched("patch -d sub -p1 -i inner.diff", &dir), ["sub/src/inner.rs"]);
    assert_eq!(patched("patch -d sub -p1 < code.diff", &dir), ["sub/src/lib.rs"]);
    assert_eq!(patched("git apply --directory=lib code.diff", &dir), ["lib/src/lib.rs"]);
    assert_eq!(patched("git apply missing.diff", &dir), [UNREAD_PATH]);
    assert_eq!(patched("patch -p1 < missing.diff", &dir), [UNREAD_PATH]);
    assert!(patched("git apply --check missing.diff", &dir).is_empty());
    assert!(patched("git apply notes.diff 2>&1", &dir).is_empty());
}

#[test]
fn spaced_and_quoted_header_names_are_read() {
    let dir = folder("patch-headers");
    assert!(patched("git apply spaced.diff", &dir).contains(&"my file.rs".to_string()));
    assert_eq!(patched("git apply quoted.diff", &dir), ["q\tb.rs"]);
    assert_eq!(patched("git apply nameless.diff", &dir), [UNREAD_PATH]);
    assert_eq!(patched("git apply badquote.diff", &dir), [UNREAD_PATH]);
}

fn judged(command: &str) -> Option<String> {
    let words: Vec<&str> = command.split(' ').skip(1).collect();
    let git = kit_shell::git_subcommand::git_command(&words);
    git_discard(&git, env!("CARGO_TARGET_TMPDIR"), &Env::from_process()).map(|d| d.verb)
}

#[test]
fn a_value_glued_to_a_short_option_is_no_flag() {
    assert_eq!(judged("git clean -fden").as_deref(), Some("git clean"));
    assert_eq!(judged("git clean -fdn"), None);
    assert_eq!(judged("git checkout -bfeature"), None);
}

#[test]
fn a_forced_checkout_is_a_sweep_whatever_branch_it_makes() {
    for command in ["git checkout -f -B x", "git checkout -fb x", "git checkout --force --orphan x"] {
        assert_eq!(judged(command).as_deref(), Some("git checkout -f"), "{command}");
    }
    assert_eq!(judged("git checkout -B x"), None);
}

#[test]
fn a_restore_of_the_work_tree_is_judged_with_the_index_named_too() {
    let env = Env::from_process();
    for command in [
        "git restore --staged --worktree x",
        "git restore -SW x",
        "git restore --staged --work x",
        "git restore --staged --w x",
    ] {
        assert!(discards_blind(command, &env), "{command}");
        assert!(judged(command).is_some(), "{command}");
    }
    for harmless in ["git restore --staged x", "git restore -S x"] {
        assert!(!discards_blind(harmless, &env), "{harmless}");
        assert_eq!(judged(harmless), None, "{harmless}");
    }
}

#[test]
fn an_escaped_quote_in_an_ansi_string_hides_no_substitution() {
    assert_eq!(substitution_bodies(r"echo $'it\'s' $(rm a)"), ["rm a"]);
    assert!(substitution_bodies(r"echo $(printf $'a\')' x; rm a)").contains(&r"printf $'a\')' x; rm a".to_string()));
    assert!(heredoc_substitutions(r"$(echo $'\')'; rm a)").contains(&r"echo $'\')'; rm a".to_string()));
    assert!(substitution_bodies(r"echo $'it\'s $5'").is_empty());
    assert_eq!(substitution_bodies(r"echo \$'a\' $(rm a)"), ["rm a"]);
    let none: Value = json!(substitution_bodies("echo 'it is $(fine)'"));
    assert_eq!(none, json!([]));
}
