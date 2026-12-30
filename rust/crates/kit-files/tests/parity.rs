//! The same lines through the JavaScript commands and through this library, each on a repo of its own: the same output,
//! error text, exit code, files and git state.

mod sides;

use kit_base::exec::node_cli;
use kit_base::Env;
use sides::{link_folder, numbered, Sides};

const DEVICE: &str = "{dir}/outside";

#[test]
fn lines_move_the_same() {
    let sides = Sides::new("move-lines");
    sides.commit(&[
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
        sides.agree("move-lines", line);
    }
}

#[test]
fn a_refused_move_is_refused_the_same() {
    let sides = Sides::new("move-refused");
    sides.commit(&[("g.cpp", &numbered(6, "\n")), ("h.cpp", &numbered(2, "\n"))]);
    sides.write(&[("repo/fresh.cpp", &numbered(4, "\n")), ("outside/far.cpp", &numbered(4, "\n")), ("repo/.gitignore", "")]);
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
        assert_eq!(sides.agree("move-lines", line).code, 1, "{line:?}");
    }
    sides.each(|side| link_folder(&side.path("outside"), &side.path("repo/linked")));
    assert!(sides.agree("move-lines", &["g.cpp", "1=linked/x.cpp"]).stderr.contains("outside the git root"));
    sides.write(&[("repo/real/a.cpp", "a\n")]);
    sides.each(|side| link_folder(&side.path("repo/real"), &side.path("repo/inner")));
    assert!(sides.agree("move-lines", &["g.cpp", "1=inner/x.cpp"]).stderr.contains("is a symlink"));
    assert!(sides.agree_in("move-lines", &["far.cpp", "1=x.cpp"], DEVICE).stderr.contains("not inside a git repository"));
}

#[test]
fn a_file_a_tool_saved_moves_and_one_changed_since_does_not() {
    let sides = Sides::new("move-saved");
    sides.commit(&[("a.cpp", "a\n")]);
    sides.write(&[("repo/saved.cpp", &numbered(5, "\n")), ("repo/changed.cpp", &numbered(5, "\n"))]);
    sides.each(|side| ["saved.cpp", "changed.cpp"].iter().for_each(|file| side.record_save(file)));
    sides.write(&[("repo/changed.cpp", &numbered(6, "\n"))]);
    assert_eq!(sides.agree("move-lines", &["saved.cpp", "1-2=saved-part.cpp"]).code, 0);
    assert_eq!(sides.agree("move-lines", &["saved-part.cpp", "1=saved-more.cpp"]).code, 0, "the move is on record itself");
    assert_eq!(sides.agree("move-lines", &["changed.cpp", "1=changed-part.cpp"]).code, 1);
}

/// A file edited by hand stays unrecorded, whichever way its lines go.
#[test]
fn a_move_records_no_hand_edit_as_a_tools_own() {
    let sides = Sides::new("move-credit");
    sides.commit(&[("clean.cpp", &numbered(5, "\n")), ("crlf.cpp", &numbered(5, "\r\n")), ("edited.cpp", "a\n"), ("part.cpp", "a\n"), ("kept.cpp", "a\n")]);
    sides.write(&[("repo/edited.cpp", &numbered(5, "\n")), ("repo/part.cpp", "by hand\n")]);
    let recorded = |file: &str| {
        let [old, new] = sides.recorded(file);
        assert_eq!(old, new, "{file}");
        new
    };
    sides.agree("move-lines", &["clean.cpp", "1=new.cpp", "--append", "2=part.cpp", "3=kept.cpp"]);
    assert!(recorded("clean.cpp") && recorded("new.cpp") && recorded("kept.cpp"), "committed text and a new file");
    assert!(!recorded("part.cpp"), "lines written by hand stood in it");
    sides.agree("move-lines", &["crlf.cpp", "1=crlf-new.cpp"]);
    assert!(recorded("crlf.cpp") && recorded("crlf-new.cpp"));
    sides.agree("move-lines", &["edited.cpp", "1=from-edited.cpp"]);
    assert!(!recorded("edited.cpp") && !recorded("from-edited.cpp"), "the source was edited by hand");
    sides.agree("move-lines", &["--append", "clean.cpp", "1=kept.cpp"]);
    assert!(recorded("clean.cpp") && recorded("kept.cpp"), "what a move recorded stays accounted for");
}

#[test]
fn the_kits_own_hooks_do_not_move() {
    let sides = Sides::new("move-kit");
    sides.commit(&[("package.json", "{\"name\":\"claude-kit\"}\n"), ("hooks/gate.mjs", &numbered(4, "\n")), ("lib.mjs", &numbered(4, "\n"))]);
    assert_eq!(sides.agree("move-lines", &["lib.mjs", "1=hooks/part.mjs"]).code, 1);
    assert_eq!(sides.agree("move-lines", &["hooks/gate.mjs", "1=gate-part.mjs"]).code, 1);
    assert_eq!(sides.agree("move-lines", &["lib.mjs", "1=lib-part.mjs"]).code, 0);
}

/// Old: a/old.rs, a/shared.rs, a/sub/gone.rs, a/large.txt. HEAD: another a/shared.rs, a/sub/new.rs, and neither old.rs nor gone.rs.
fn history(label: &str) -> Sides {
    let sides = Sides::new(label);
    let large = "x".repeat(3 << 19);
    sides.commit(&[("a/old.rs", "fn old() {}\n"), ("a/shared.rs", "fn shared_v1() {}\n"), ("a/sub/gone.rs", "fn gone() {}\n"), ("b/other.rs", "fn other() {}\n"), ("a/crlf.rs", "one\r\ntwo\r\n")]);
    sides.git(&["tag", "old"]);
    sides.git(&["rm", "-q", "a/old.rs", "a/sub/gone.rs"]);
    sides.commit(&[("a/shared.rs", "fn shared_v2() {}\n"), ("a/sub/new.rs", "fn new() {}\n"), ("a/large.txt", &large), ("a/sub/two words.rs", "fn two() {}\n")]);
    sides
}

const OLD: &[&str] = &["old", "a"];
const BACK: &[&str] = &["--back", "a"];

#[test]
fn folders_go_to_a_revision_and_back_the_same() {
    let sides = history("restore");
    let there = sides.agree("restore-tree", OLD);
    assert!(there.stdout.contains("3 written, 3 removed") && there.stdout.contains("restore-tree --back a"), "{there:?}");
    assert!(sides.agree("restore-tree", OLD).stdout.contains("0 written, 0 removed"));
    assert_eq!(sides.agree("restore-tree", BACK).code, 0);
    for line in [&["--dry-run", "old", "a", "b"] as &[&str], &["old", "a/sub", "b/"], &["HEAD", "a"], &["old", "none"], &["--back", "a", "b"]] {
        assert_eq!(sides.agree("restore-tree", line).code, 0, "{line:?}");
    }
    assert_eq!(sides.agree_in("restore-tree", &["old", "sub"], "{dir}/repo/a").code, 0);
    assert_eq!(sides.agree("restore-tree", BACK).code, 0);
}

#[test]
fn files_a_raw_checkout_left_go_the_same() {
    let sides = history("restore-raw");
    sides.git(&["checkout", "old", "--", "a"]);
    assert_eq!(sides.agree("restore-tree", BACK).code, 0, "staged");
    sides.git(&["checkout", "old", "--", "a"]);
    sides.git(&["reset", "-q"]);
    assert_eq!(sides.agree("restore-tree", BACK).code, 0, "untracked");
}

#[test]
fn work_no_commit_holds_is_kept_the_same() {
    let sides = history("restore-kept");
    sides.write(&[("repo/a/brand-new.rs", "fn brand_new() {}\n")]);
    assert!(sides.agree("restore-tree", OLD).stdout.contains("left alone"));
    assert_eq!(sides.agree("restore-tree", BACK).code, 0);
    sides.git(&["add", "a/brand-new.rs"]);
    assert!(sides.agree("restore-tree", BACK).stderr.contains("would be deleted"));

    let sides = history("restore-edited");
    sides.write(&[("repo/a/shared.rs", "fn uncommitted() {}\n"), ("repo/a/old.rs", "fn my_new_old() {}\n")]);
    assert!(sides.agree("restore-tree", OLD).stderr.contains("2 file(s)"));
    assert_eq!(sides.agree("restore-tree", BACK).code, 1);

    let sides = history("restore-staged");
    sides.write(&[("repo/a/shared.rs", "fn staged_only() {}\n"), ("repo/a/old.rs", "fn staged_new() {}\n")]);
    sides.git(&["add", "a"]);
    sides.write(&[("repo/a/shared.rs", "fn shared_v1() {}\n"), ("repo/a/old.rs", "fn old() {}\n")]);
    assert!(sides.agree("restore-tree", BACK).stderr.contains("a staged change"));
}

/// The folder `a/sub` is gone and a link to an equal folder outside the repo stands in its place.
#[test]
fn a_folder_replaced_by_a_link_leads_no_change_outside_the_repo() {
    for line in [OLD, BACK, &["--dry-run", "old", "a"], &["old", "a/sub"]] {
        let sides = history("restore-link");
        sides.each(|side| {
            std::fs::rename(side.path("repo/a/sub"), side.path("outside/sub")).expect("moved out");
            link_folder(&side.path("outside/sub"), &side.path("repo/a/sub"));
        });
        let refused = sides.agree("restore-tree", line);
        assert!(refused.code == 1 && refused.stderr.contains("is a link"), "{line:?}: {refused:?}");
        for file in ["new.rs", "two words.rs"] {
            sides.each(|side| assert!(std::path::Path::new(&side.path(&format!("outside/sub/{file}"))).exists(), "{line:?} deleted {file} outside"));
        }
    }
}

#[test]
fn a_misused_restore_is_refused_the_same() {
    let sides = history("restore-misused");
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
        assert_eq!(sides.agree("restore-tree", line).code, 1, "{line:?}");
    }
}

#[test]
fn more_files_than_are_shown_and_than_one_git_call_takes() {
    let sides = Sides::new("restore-many");
    sides.commit(&[("b/one.rs", "one\n")]);
    sides.git(&["tag", "old"]);
    let many: Vec<(String, String)> = (0..230).map(|at| (format!("a/sub{}/file{at}.rs", at % 7), format!("fn f{at}() {{}}\n"))).collect();
    sides.commit(&many.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect::<Vec<_>>());
    assert!(sides.agree("restore-tree", &["--dry-run", "old", "a"]).stdout.contains("+210 more"));
    assert!(sides.agree("restore-tree", OLD).stdout.contains("0 written, 230 removed"));
    assert!(sides.agree("restore-tree", BACK).stdout.contains("230 written, 0 removed"));
}

/// Node's own delete leaves such a file on Windows and reports no fault, so only the library is asked.
#[test]
fn a_file_with_letters_beyond_ascii_goes_and_comes_back() {
    let sides = Sides::new("restore-letters");
    sides.commit(&[("a/one.rs", "one\n")]);
    sides.git(&["tag", "old"]);
    sides.commit(&[("a/ünï.rs", "two\n")]);
    let file = sides.repo() + "/a/ünï.rs";
    assert!(sides.say_new("restore-tree", OLD).stdout.contains("1 removed") && !std::path::Path::new(&file).exists());
    assert!(sides.say_new("restore-tree", BACK).stdout.contains("1 written") && std::path::Path::new(&file).exists());
}

#[test]
fn copied_code_is_found_the_same() {
    let sides = Sides::new("duplicates");
    for line in [&[] as &[&str], &["src", "more"], &["--help"], &["none"]] {
        assert_eq!(sides.agree("duplicates", line).code, 2, "{line:?}");
    }
    if node_cli("jscpd", &sides.repo(), &Env::from_process()).is_none() {
        println!("not run: jscpd is not installed");
        return;
    }
    let block = |name: &str| {
        let lines: Vec<String> = (0..30).map(|at| format!("  const total{at} = rows.reduce((sum, row) => sum + row.value{at} * {at}, {at});")).collect();
        format!("export function {name}(rows) {{\n{}\n  return total0;\n}}\n", lines.join("\n"))
    };
    sides.write(&[("repo/src/one.js", &block("one")), ("repo/src/two.js", &block("two")), ("repo/build/x.js", "let a = 1;\n")]);
    let found = sides.agree("duplicates", &["src"]);
    assert!(found.code == 1 && found.stdout.contains("over the 5% threshold"), "{found:?}");
    assert_eq!(sides.agree("duplicates", &["build"]).code, 2);
    sides.write(&[("repo/.claude-kit-ignore.yaml", "duplication:\n  - src/two.js\n")]);
    assert_eq!(sides.agree("duplicates", &["{dir}/repo/src"]).code, 0);
    assert_eq!(sides.agree("duplicates", &["."]).code, 0);
}
