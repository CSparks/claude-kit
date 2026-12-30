//! What the commands print, end with and leave in a repo, against `recorded/`: the answers of the scripts they replaced.

mod bench;

use bench::{link_folder, numbered, Bench};
use kit_base::exec::node_cli;
use kit_base::Env;

const DEVICE: &str = "{dir}/outside";

#[test]
fn lines_move_the_same() {
    let bench = Bench::new("move-lines");
    bench.commit(&[
        ("big.cpp", &numbered(10, "\n")),
        ("all.cpp", &numbered(2, "\n")),
        ("keep.cpp", &numbered(6, "\n")),
        ("crlf.cpp", &numbered(4, "\r\n")),
        ("no-break.cpp", "a\nb\nc"),
        ("mixed.cpp", "a\r\nb\nc\r\n\nd\n"),
        ("huge.cpp", &numbered(700, "\n")),
        ("[odd] name.cpp", &numbered(3, "\n")),
        ("ünï.cpp", "ä\nö\n"),
    ]);
    for line in [
        &["big.cpp", "3-5,8=sub/part.cpp", "10=tail.cpp"] as &[&str],
        &["{dir}/repo/big.cpp", "5,1-2=sub/deep/more.cpp"],
        &["all.cpp", "1-2=all-part.cpp"],
        &["keep.cpp", "1-2=tail.cpp"],
        &["--append", "keep.cpp", "1-2=tail.cpp"],
        &["keep.cpp", "2=crlf.cpp", "--append"],
        &["--dry-run", "keep.cpp", "1-2=dry.cpp"],
        &["--dry-run", "keep.cpp", "1=tail.cpp"],
        &["crlf.cpp", "2-3=crlf-out.cpp"],
        &["no-break.cpp", "2=broken-out.cpp"],
        &["mixed.cpp", "1,3-4=mixed-out.cpp"],
        &["huge.cpp", "1-650=huge-out.cpp"],
        &["huge.cpp", "1-350=huge-a.cpp", "351-700=huge-b.cpp"],
        &["[odd] name.cpp", "2=odd-out.cpp"],
        &["ünï.cpp", "1=ünï-out.cpp"],
    ] {
        bench.agree("move-lines", line);
    }
}

#[test]
fn a_refused_move_is_refused_the_same() {
    let bench = Bench::new("move-refused");
    bench.commit(&[("g.cpp", &numbered(6, "\n")), ("h.cpp", &numbered(2, "\n"))]);
    bench.write(&[("repo/fresh.cpp", &numbered(4, "\n")), ("outside/far.cpp", &numbered(4, "\n")), ("repo/.gitignore", "")]);
    for line in [
        &[] as &[&str],
        &["g.cpp"],
        &["--append", "--dry-run"],
        &["g.cpp", "1"],
        &["g.cpp", "=x.cpp"],
        &["g.cpp", "1="],
        &["g.cpp", "a-b=x.cpp"],
        &["g.cpp", "3-2=x.cpp"],
        &["g.cpp", "0=x.cpp"],
        &["g.cpp", "1-3=o1.cpp", "3-4=o2.cpp"],
        &["g.cpp", "4-9=o3.cpp"],
        &["--append", "g.cpp", "1=g.cpp"],
        &["none.cpp", "1=x.cpp"],
        &["fresh.cpp", "1=x.cpp"],
        &["{dir}/outside/far.cpp", "1=x.cpp"],
        &["g.cpp", "1={dir}/outside/leak.cpp"],
        &["--dry-run", "g.cpp", "1=../leak.cpp"],
        &["g.cpp", "1=notes.txt"],
        &["g.cpp", "1=build/gen.cpp"],
        &["g.cpp", "1=.git/hooks/pre.sh"],
        &["g.cpp", "1=.claude/hooks/x.mjs"],
        &["g.cpp", "1=.AI/x.mjs"],
        &["g.cpp", "1=.husky/x.sh"],
    ] {
        assert_eq!(bench.agree("move-lines", line).code, 1, "{line:?}");
    }
    link_folder(&bench.path("outside"), &bench.path("repo/linked"));
    assert!(bench.agree("move-lines", &["g.cpp", "1=linked/x.cpp"]).stderr.contains("outside the git root"));
    bench.write(&[("repo/real/a.cpp", "a\n")]);
    link_folder(&bench.path("repo/real"), &bench.path("repo/inner"));
    assert!(bench.agree("move-lines", &["g.cpp", "1=inner/x.cpp"]).stderr.contains("is a symlink"));
    assert!(bench.agree_in("move-lines", &["far.cpp", "1=x.cpp"], DEVICE).stderr.contains("not inside a git repository"));
}

#[test]
fn a_file_a_tool_saved_moves_and_one_changed_since_does_not() {
    let bench = Bench::new("move-saved");
    bench.commit(&[("a.cpp", "a\n")]);
    bench.write(&[("repo/saved.cpp", &numbered(5, "\n")), ("repo/changed.cpp", &numbered(5, "\n"))]);
    ["saved.cpp", "changed.cpp"].iter().for_each(|file| bench.record_save(file));
    bench.write(&[("repo/changed.cpp", &numbered(6, "\n"))]);
    assert_eq!(bench.agree("move-lines", &["saved.cpp", "1-2=saved-part.cpp"]).code, 0);
    assert_eq!(bench.agree("move-lines", &["saved-part.cpp", "1=saved-more.cpp"]).code, 0, "the move is on record itself");
    assert_eq!(bench.agree("move-lines", &["changed.cpp", "1=changed-part.cpp"]).code, 1);
}

/// A file edited by hand stays unrecorded, whichever way its lines go.
#[test]
fn a_move_records_no_hand_edit_as_a_tools_own() {
    let bench = Bench::new("move-credit");
    bench.commit(&[("clean.cpp", &numbered(5, "\n")), ("crlf.cpp", &numbered(5, "\r\n")), ("edited.cpp", "a\n"), ("part.cpp", "a\n"), ("kept.cpp", "a\n")]);
    bench.write(&[("repo/edited.cpp", &numbered(5, "\n")), ("repo/part.cpp", "by hand\n")]);
    let recorded = |file: &str| bench.is_recorded(file);
    bench.agree("move-lines", &["clean.cpp", "1=new.cpp", "--append", "2=part.cpp", "3=kept.cpp"]);
    assert!(recorded("clean.cpp") && recorded("new.cpp") && recorded("kept.cpp"), "committed text and a new file");
    assert!(!recorded("part.cpp"), "lines written by hand stood in it");
    bench.agree("move-lines", &["crlf.cpp", "1=crlf-new.cpp"]);
    assert!(recorded("crlf.cpp") && recorded("crlf-new.cpp"));
    bench.agree("move-lines", &["edited.cpp", "1=from-edited.cpp"]);
    assert!(!recorded("edited.cpp") && !recorded("from-edited.cpp"), "the source was edited by hand");
    bench.agree("move-lines", &["--append", "clean.cpp", "1=kept.cpp"]);
    assert!(recorded("clean.cpp") && recorded("kept.cpp"), "what a move recorded stays accounted for");
}

#[test]
fn the_kits_own_hooks_do_not_move() {
    let bench = Bench::new("move-kit");
    bench.commit(&[("package.json", "{\"name\":\"claude-kit\"}\n"), ("hooks/gate.mjs", &numbered(4, "\n")), ("lib.mjs", &numbered(4, "\n"))]);
    assert_eq!(bench.agree("move-lines", &["lib.mjs", "1=hooks/part.mjs"]).code, 1);
    assert_eq!(bench.agree("move-lines", &["hooks/gate.mjs", "1=gate-part.mjs"]).code, 1);
    assert_eq!(bench.agree("move-lines", &["lib.mjs", "1=lib-part.mjs"]).code, 0);
}

/// Old: a/old.rs, a/shared.rs, a/sub/gone.rs, a/large.txt. HEAD: another a/shared.rs, a/sub/new.rs, and neither old.rs nor gone.rs.
fn history(label: &str) -> Bench {
    let bench = Bench::new(label);
    let large = "x".repeat(3 << 19);
    bench.commit(&[("a/old.rs", "fn old() {}\n"), ("a/shared.rs", "fn shared_v1() {}\n"), ("a/sub/gone.rs", "fn gone() {}\n"), ("b/other.rs", "fn other() {}\n"), ("a/crlf.rs", "one\r\ntwo\r\n")]);
    bench.git(&["tag", "old"]);
    bench.git(&["rm", "-q", "a/old.rs", "a/sub/gone.rs"]);
    bench.commit(&[("a/shared.rs", "fn shared_v2() {}\n"), ("a/sub/new.rs", "fn new() {}\n"), ("a/large.txt", &large), ("a/sub/two words.rs", "fn two() {}\n")]);
    bench
}

const OLD: &[&str] = &["old", "a"];
const BACK: &[&str] = &["--back", "a"];

#[test]
fn folders_go_to_a_revision_and_back_the_same() {
    let bench = history("restore");
    let there = bench.agree("restore-tree", OLD);
    assert!(there.stdout.contains("3 written, 3 removed") && there.stdout.contains("restore-tree --back a"), "{there:?}");
    assert!(bench.agree("restore-tree", OLD).stdout.contains("0 written, 0 removed"));
    assert_eq!(bench.agree("restore-tree", BACK).code, 0);
    for line in [&["--dry-run", "old", "a", "b"] as &[&str], &["old", "a/sub", "b/"], &["HEAD", "a"], &["old", "none"], &["--back", "a", "b"]] {
        assert_eq!(bench.agree("restore-tree", line).code, 0, "{line:?}");
    }
    assert_eq!(bench.agree_in("restore-tree", &["old", "sub"], "{dir}/repo/a").code, 0);
    assert_eq!(bench.agree("restore-tree", BACK).code, 0);
}

#[test]
fn files_a_raw_checkout_left_go_the_same() {
    let bench = history("restore-raw");
    bench.git(&["checkout", "old", "--", "a"]);
    assert_eq!(bench.agree("restore-tree", BACK).code, 0, "staged");
    bench.git(&["checkout", "old", "--", "a"]);
    bench.git(&["reset", "-q"]);
    assert_eq!(bench.agree("restore-tree", BACK).code, 0, "untracked");
}

#[test]
fn work_no_commit_holds_is_kept_the_same() {
    let bench = history("restore-kept");
    bench.write(&[("repo/a/brand-new.rs", "fn brand_new() {}\n")]);
    assert!(bench.agree("restore-tree", OLD).stdout.contains("left alone"));
    assert_eq!(bench.agree("restore-tree", BACK).code, 0);
    bench.git(&["add", "a/brand-new.rs"]);
    assert!(bench.agree("restore-tree", BACK).stderr.contains("would be deleted"));

    let bench = history("restore-edited");
    bench.write(&[("repo/a/shared.rs", "fn uncommitted() {}\n"), ("repo/a/old.rs", "fn my_new_old() {}\n")]);
    assert!(bench.agree("restore-tree", OLD).stderr.contains("2 file(s)"));
    assert_eq!(bench.agree("restore-tree", BACK).code, 1);

    let bench = history("restore-staged");
    bench.write(&[("repo/a/shared.rs", "fn staged_only() {}\n"), ("repo/a/old.rs", "fn staged_new() {}\n")]);
    bench.git(&["add", "a"]);
    bench.write(&[("repo/a/shared.rs", "fn shared_v1() {}\n"), ("repo/a/old.rs", "fn old() {}\n")]);
    assert!(bench.agree("restore-tree", BACK).stderr.contains("a staged change"));
}

/// The entry of a submodule is no work to discard, and one that is not to be reset is not read.
#[test]
fn a_submodule_and_work_staged_elsewhere_stay_the_same() {
    let bench = history("restore-submodule");
    let pin = bench.git(&["rev-parse", "HEAD"]);
    bench.git(&["update-index", "--add", "--cacheinfo", &format!("160000,{},vendor/fw", pin.trim())]);
    std::fs::create_dir_all(bench.path("repo/vendor/fw")).expect("a folder");
    bench.git(&["commit", "-q", "-m", "mount"]);
    bench.write(&[("repo/b/other.rs", "fn staged_elsewhere() {}\n")]);
    bench.git(&["add", "b/other.rs"]);
    for line in [BACK, &["--back", "vendor/fw"]] {
        let kept = bench.agree("restore-tree", line);
        assert!(kept.code == 0 && kept.stderr.is_empty() && !kept.stdout.contains("vendor/fw/"), "{line:?}: {kept:?}");
        assert_eq!(bench.git(&["diff", "--cached", "--name-only"]).trim(), "b/other.rs");
    }
}

/// The folder `a/sub` is gone and a link to an equal folder outside the repo stands in its place.
#[test]
fn a_folder_replaced_by_a_link_leads_no_change_outside_the_repo() {
    for (at, line) in [OLD, BACK, &["--dry-run", "old", "a"], &["old", "a/sub"]].into_iter().enumerate() {
        let bench = history(&format!("restore-link-{at}"));
        std::fs::rename(bench.path("repo/a/sub"), bench.path("outside/sub")).expect("moved out");
        link_folder(&bench.path("outside/sub"), &bench.path("repo/a/sub"));
        let refused = bench.agree("restore-tree", line);
        assert!(refused.code == 1 && refused.stderr.contains("is a link"), "{line:?}: {refused:?}");
        for file in ["new.rs", "two words.rs"] {
            assert!(std::path::Path::new(&bench.path(&format!("outside/sub/{file}"))).exists(), "{line:?} deleted {file} outside");
        }
    }
}

#[test]
fn a_misused_restore_is_refused_the_same() {
    let bench = history("restore-misused");
    for line in [
        &[] as &[&str],
        &["old"],
        &["--back"],
        &["--force", "old", "a"],
        &["none", "a"],
        &["-x", "a"],
        &["old", "."],
        &["old", "../outside"],
        &["old", "{dir}/outside"],
        &["old", ".git"],
        &["old", ".git/hooks"],
    ] {
        assert_eq!(bench.agree("restore-tree", line).code, 1, "{line:?}");
    }
}

#[test]
fn more_files_than_are_shown_and_than_one_git_call_takes() {
    let bench = Bench::new("restore-many");
    bench.commit(&[("b/one.rs", "one\n")]);
    bench.git(&["tag", "old"]);
    let many: Vec<(String, String)> = (0..230).map(|at| (format!("a/sub{}/file{at}.rs", at % 7), format!("fn f{at}() {{}}\n"))).collect();
    bench.commit(&many.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect::<Vec<_>>());
    assert!(bench.agree("restore-tree", &["--dry-run", "old", "a"]).stdout.contains("+210 more"));
    assert!(bench.agree("restore-tree", OLD).stdout.contains("0 written, 230 removed"));
    assert!(bench.agree("restore-tree", BACK).stdout.contains("230 written, 0 removed"));
}

#[test]
fn a_file_with_letters_beyond_ascii_goes_and_comes_back() {
    let bench = Bench::unrecorded("restore-letters");
    bench.commit(&[("a/one.rs", "one\n")]);
    bench.git(&["tag", "old"]);
    bench.commit(&[("a/ünï.rs", "two\n")]);
    let file = bench.path("repo/a/ünï.rs");
    assert!(bench.say("restore-tree", OLD).stdout.contains("1 removed") && !std::path::Path::new(&file).exists());
    assert!(bench.say("restore-tree", BACK).stdout.contains("1 written") && std::path::Path::new(&file).exists());
}

#[test]
fn copied_code_is_found_the_same() {
    let bench = Bench::new("duplicates");
    for line in [&[] as &[&str], &["src", "more"], &["--help"], &["none"]] {
        assert_eq!(bench.agree("duplicates", line).code, 2, "{line:?}");
    }
    // What a scan prints is the scanner's own text, another with another version of it.
    let bench = Bench::unrecorded("duplicates-scan");
    if node_cli("jscpd", &bench.path("repo"), &Env::from_process()).is_none() {
        println!("not run: jscpd is not installed");
        return;
    }
    let block = |name: &str| {
        let lines: Vec<String> = (0..30).map(|at| format!("  const total{at} = rows.reduce((sum, row) => sum + row.value{at} * {at}, {at});")).collect();
        format!("export function {name}(rows) {{\n{}\n  return total0;\n}}\n", lines.join("\n"))
    };
    bench.write(&[("repo/src/one.js", &block("one")), ("repo/src/two.js", &block("two")), ("repo/build/x.js", "let a = 1;\n")]);
    let found = bench.say("duplicates", &["src"]);
    assert!(found.code == 1 && ["over the 5% threshold", "one.js", "two.js"].iter().all(|told| found.stdout.contains(told)), "{found:?}");
    assert_eq!(bench.say("duplicates", &["build"]).code, 2);
    bench.write(&[("repo/.claude-kit-ignore.yaml", "duplication:\n  - src/two.js\n")]);
    let left_out = bench.say("duplicates", &["{dir}/repo/src"]);
    assert!(left_out.code == 0 && left_out.stdout.contains("within the 5%"), "{left_out:?}");
    assert_eq!(bench.say("duplicates", &["."]).code, 0);
}
