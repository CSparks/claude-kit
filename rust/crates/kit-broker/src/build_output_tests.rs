use super::*;
use crate::scratch::Scratch;

fn repo(name: &str) -> (Scratch, Env) {
    let dir = Scratch::new(name);
    let env = Env::from_process();
    assert!(git_try(&["init", "-q"], &dir.root(), &env).ok);
    (dir, env)
}

fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

#[test]
fn a_marked_tree_holds_output_and_a_tracked_file_in_it_does_not() {
    let (dir, env) = repo("output-cmake");
    let top = slashed(&dir.root());
    let cache = format!("CMAKE_CACHEFILE_DIR:INTERNAL={top}/out\r\nCMAKE_HOME_DIRECTORY:INTERNAL={top}\r\n");
    dir.write("out/CMakeCache.txt", &cache);
    dir.write("out/gen/a.h", "");
    let mut judge = BuildOutputJudge::new(&dir.root(), JudgeOptions::default(), &env);
    assert!(judge.is_output("out/gen/a.h"));
    assert!(!judge.is_output("src/a.c"));
    let refuse = |_: &str| false;
    let mut strict = BuildOutputJudge::new(&dir.root(), JudgeOptions { marker_stands: &refuse, ignored_stands: true }, &env);
    assert!(!strict.is_output("out/gen/a.h"));
    assert!(git_try(&["add", "out/gen/a.h"], &dir.root(), &env).ok);
    let mut again = BuildOutputJudge::new(&dir.root(), JudgeOptions::default(), &env);
    assert!(!again.is_output("out/gen/a.h"));
}

#[test]
fn a_cache_that_claims_another_place_vouches_for_nothing() {
    let (dir, env) = repo("output-forged");
    let top = slashed(&dir.root());
    dir.write("src/CMakeCache.txt", &format!("CMAKE_CACHEFILE_DIR:INTERNAL={top}/elsewhere\nCMAKE_HOME_DIRECTORY:INTERNAL={top}\n"));
    dir.write("web/.next/BUILD_ID", "abc_1-2\n");
    dir.write("dist/BUILD_ID", "abc\n");
    dir.write("db/compile_commands.json", r#"[{"directory":".","file":"a.c"}]"#);
    let mut judge = BuildOutputJudge::new(&dir.root(), JudgeOptions::default(), &env);
    assert!(!judge.is_output("src/a.c"));
    assert!(judge.is_output("web/.next/server/x.js"));
    assert!(!judge.is_output("dist/x.js"));
    assert!(judge.is_output("db/a.o"));
}

#[test]
fn an_ignored_path_counts_only_when_the_caller_says_so() {
    let (dir, env) = repo("output-ignored");
    dir.write(".gitignore", "gen/\n");
    let mut judge = BuildOutputJudge::new(&dir.root(), JudgeOptions::default(), &env);
    assert!(judge.is_output("gen/x.txt"));
    let mut strict = BuildOutputJudge::new(&dir.root(), JudgeOptions { ignored_stands: false, ..JudgeOptions::default() }, &env);
    assert!(!strict.is_output("gen/x.txt"));
}

#[test]
fn marker_and_ignore_words_are_whole_words() {
    for command in ["cp x build.ninja", "BUILD_ID", "cat out/CMAKECACHE.TXT;"] {
        assert!(marker_mentioned(command), "{command}");
    }
    for command in ["cp x my-build.ninja", "BUILD_IDS", "ls"] {
        assert!(!marker_mentioned(command), "{command}");
    }
    assert!(ignore_edit_mentioned("echo a >> .git/info/exclude"));
    assert!(!ignore_edit_mentioned("echo a"));
}
