//! What reads the disk: repos against git, the cache shared with node, folders.

mod common;

use common::{git, init_repo, Scratch};
use kit_base::jspath::slashed;
use kit_base::repo_fs::{head_commit, repo_top};
use kit_base::stat_cache::{stat_cached, stat_markdown_files};
use kit_base::{paths, private_dir, short_names, tree_walk, Env};
use serde_json::{json, Value};

fn commit(dir: &str, scratch_file: &str) {
    std::fs::write(format!("{dir}/{scratch_file}"), "x\n").expect("write");
    git(dir, &["add", scratch_file]);
    git(dir, &["commit", "-q", "-m", scratch_file]);
}

fn link_folder(link: &str, target: &str) {
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", link, target]).output().expect("mklink");
        assert!(made.status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("link");
}

#[test]
fn the_top_and_head_of_a_repo_are_what_git_says() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    let repo = scratch.folder("Repo");
    let nested = scratch.folder("Repo/a/b");
    let library = scratch.folder("lib");
    let plain = scratch.folder("plain");
    init_repo(&repo);
    init_repo(&library);
    commit(&library, "lib.txt");
    assert_eq!(head_commit(&repo_top(&repo, &env).expect("top")), "");
    commit(&repo, "one.txt");
    git(&repo, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", &library, "vendor"]);
    git(&repo, &["commit", "-q", "-m", "sub"]);
    let link = scratch.at("link");
    link_folder(&link, &scratch.at("Repo/a"));

    let submodule = scratch.at("Repo/vendor");
    let file = scratch.write("Repo/file.txt", "x");
    let mut places = vec![repo.clone(), nested, format!("{link}/b"), submodule.clone(), plain, scratch.at("Repo/gone"), file];
    if cfg!(windows) {
        places.push(scratch.at("repo/A"));
    }
    for dir in &places {
        let git_says = if std::path::Path::new(dir).is_dir() { git(dir, &["rev-parse", "--show-toplevel"]) } else { String::new() };
        assert_eq!(repo_top(dir, &env), Some(git_says), "{dir}");
    }
    assert_eq!(repo_top(&scratch.at("Repo/.git"), &env), None);
    scratch.folder("Repo/a/.git");
    assert_eq!(repo_top(&scratch.at("Repo/a"), &env), None);
    std::fs::remove_dir(scratch.at("Repo/a/.git")).expect("remove");
    let mut pointed = env.clone();
    pointed.set("GIT_DIR", &format!("{repo}/.git"));
    assert_eq!(repo_top(&repo, &pointed), None);

    let same_head = |dir: &str| assert_eq!(head_commit(&repo_top(dir, &env).expect("top")), git(dir, &["rev-parse", "HEAD"]), "{dir}");
    same_head(&repo);
    same_head(&submodule);
    git(&repo, &["pack-refs", "--all"]);
    same_head(&repo);
    git(&repo, &["checkout", "-q", "--detach"]);
    same_head(&repo);

    assert_eq!(paths::git_root(&scratch.at("Repo/a"), &env), slashed(&repo));
    assert_eq!(paths::git_root_of_file(&scratch.at("Repo/new/er/x.rs"), &env), slashed(&repo));
    assert_eq!(paths::git_root_of_file_checked(&scratch.at("plain/x"), &env), Ok(String::new()));
    assert_eq!(slashed(&paths::superproject_of(&submodule, &env)), slashed(&repo));
    assert!(paths::adopted(&repo) == false && paths::central_data_root(&repo, &env).is_none());
}

#[test]
fn a_project_is_named_and_its_stores_are_found() {
    let scratch = Scratch::new();
    scratch.write("proj/.ai/config.yml", "ids:\n");
    scratch.write("proj/sub/Cargo.toml", "");
    let proj = scratch.at("proj");
    let deep = scratch.folder("proj/sub/src");
    assert_eq!(paths::store_root(&deep), Some(proj.clone()));
    assert_eq!(paths::project_root(&deep), scratch.at("proj/sub"));
    assert_eq!(paths::project_name(&proj), "proj");
    scratch.write("proj/.claude-project", "note\r\nproject:  named one \r\n");
    assert_eq!(paths::project_name(&proj), "named one");
    assert!(paths::adopted(&proj));
}

const CACHE_SCRIPT: &str = r#"
  process.env.CLAUDE_KIT_CACHE_DIR = input.cache;
  const { statCached, statMarkdownFiles } = await import('./hooks/lib/stat-cache.mjs');
  let computed = 0;
  const values = statCached(input.name, statMarkdownFiles(input.dir), (p) => { computed += 1; return { length: p.length, half: 0.5 }; });
  console.log(JSON.stringify({ computed, values }));
"#;

#[test]
fn the_stat_cache_is_shared_with_node() {
    let scratch = Scratch::new();
    for name in ["b.md", "a.md", "skip.txt"] {
        scratch.write(&format!("store/{name}"), name);
    }
    let dir = scratch.at("store");
    let cache = scratch.folder("cache");
    let files = stat_markdown_files(&dir, |_| false);
    assert_eq!(files.len(), 2);
    let mut computed = 0;
    let mut run = |name: &str, files: &[_]| {
        stat_cached(&cache, name, files, |path| {
            computed += 1;
            json!({ "length": path.len(), "half": 0.5 })
        });
        std::mem::take(&mut computed)
    };

    let theirs = common::node(CACHE_SCRIPT, &json!({ "cache": cache, "dir": dir, "name": "node-first" }));
    assert_eq!(theirs["computed"], Value::from(2));
    assert_eq!(run("node-first", &files), 0, "every entry node wrote is a hit");

    assert_eq!(run("rust-first", &files), 2);
    assert_eq!(run("rust-first", &files), 0);
    let theirs = common::node(CACHE_SCRIPT, &json!({ "cache": cache, "dir": dir, "name": "rust-first" }));
    assert_eq!(theirs["computed"], Value::from(0), "every entry Rust wrote is a hit");

    scratch.write("store/a.md", "longer now");
    assert_eq!(run("rust-first", &stat_markdown_files(&dir, |_| false)), 1);
    scratch.write("cache/bad.json", "{not json");
    assert_eq!(run("bad", &files), 2);
    assert_eq!(kit_base::stat_cache::path_key(r"C:\A\b"), kit_base::stat_cache::path_key("c:/a/B"));
}

#[test]
fn the_tree_walk_agrees_with_the_javascript() {
    let scratch = Scratch::new();
    for file in ["b.rs", "A.md", "src/z.ts", "src/deep/y.py", "node_modules/x.js", ".hidden/h", "nested/.git/HEAD", "Old/q.js"] {
        scratch.write(&format!("repo/{file}"), "x");
    }
    let repo = scratch.at("repo");
    let script = r#"
      const { walkTree } = await import('./scripts/tree-walk.mjs');
      console.log(JSON.stringify([...walkTree(input)].map(([rel, e]) => [rel, e.files, e.dirs])));
    "#;
    let theirs = common::node(script, &json!(repo));
    let ours: Vec<Value> = tree_walk::walk_tree(&repo, "").into_iter().map(|(rel, e)| json!([rel, e.files, e.dirs])).collect();
    assert_eq!(theirs, json!(ours));
    assert!(!tree_walk::walk_tree(&repo, "old").iter().any(|(rel, _)| rel == "Old"));
    assert!(tree_walk::is_source("a.RHAI") && !tree_walk::is_source("a.md"));
}

#[test]
fn markdown_files_come_in_the_order_node_lists_them() {
    let scratch = Scratch::new();
    for name in ["b.md", "A.md", "a-2.md", "_c.md", "Z.md", "é.md", "10.md", "9.md"] {
        scratch.write(&format!("store/{name}"), "x");
    }
    let dir = scratch.at("store");
    let script = r#"
      const { statMarkdownFiles } = await import('./hooks/lib/stat-cache.mjs');
      console.log(JSON.stringify(statMarkdownFiles(input).map((f) => f.name)));
    "#;
    let ours: Vec<String> = stat_markdown_files(&dir, |_| false).into_iter().map(|f| f.name).collect();
    assert_eq!(common::node(script, &json!(dir)), json!(ours));
}

/// Two faults of the JavaScript, kept: a `.git` holding only `HEAD` counts as a repo, and a pointer name is used as is.
#[test]
fn the_kept_faults_are_the_javascripts_own() {
    let scratch = Scratch::new();
    scratch.write("bare/.git/HEAD", "ref: refs/heads/main\n");
    scratch.write("named/.claude-project", "project: ../x\n");
    let script = r#"
      const { repoTop } = await import('./hooks/lib/repo-fs.mjs');
      const { projectName } = await import('./hooks/lib/paths.mjs');
      console.log(JSON.stringify([repoTop(input.bare), projectName(input.named)]));
    "#;
    let (bare, named) = (scratch.at("bare"), scratch.at("named"));
    let ours = json!([repo_top(&bare, &Env::from_process()), paths::project_name(&named)]);
    assert_eq!(common::node(script, &json!({ "bare": bare, "named": named })), ours);
    assert_eq!(ours, json!([slashed(&bare), "../x"]));
    assert_eq!(git(&bare, &["rev-parse", "--show-toplevel"]), "");
}

#[test]
fn a_script_is_itself_through_a_link_and_a_large_output_is_read_whole() {
    let scratch = Scratch::new();
    let script = scratch.write("real/probe.mjs", "");
    let other = scratch.write("real/other.mjs", "");
    let link = scratch.at("link");
    link_folder(&link, &scratch.at("real"));
    assert!(kit_base::is_main::is_main(&script, &format!("{link}/probe.mjs")));
    assert!(!kit_base::is_main::is_main(&script, &other) && !kit_base::is_main::is_main(&script, ""));

    let env = Env::from_process();
    let repo = scratch.folder("big");
    init_repo(&repo);
    let size = 3 * 1024 * 1024;
    scratch.write("big/big.txt", &"x".repeat(size));
    let blob = git(&repo, &["hash-object", "-w", "big.txt"]);
    assert_eq!(kit_base::exec::git(&["cat-file", "blob", &blob], &repo, &env).len(), size);
    assert!(!kit_base::exec::git_try(&["cat-file", "blob", "deadbeef"], &repo, &env).ok);
}

#[test]
fn private_files_are_written_once_and_replaced() {
    let scratch = Scratch::new();
    let mut env = Env::from_process();
    env.set("CLAUDE_KIT_TURN_STATE", &scratch.folder("state"));
    let dir = private_dir::private_dir("drafts", &env);
    assert!(dir.starts_with(&scratch.at("state")), "{dir}");
    link_folder(&scratch.at("state/linked"), &scratch.folder("elsewhere"));
    assert_eq!(private_dir::private_dir("linked", &env), "");
    let file = format!("{dir}/a");
    assert!(private_dir::write_exclusive(&file, "one"));
    assert!(!private_dir::write_exclusive(&file, "two"));
    assert_eq!(private_dir::read_private(&file), "one");
    assert!(private_dir::write_replacing(&dir, "a", "three"));
    assert_eq!(private_dir::read_private(&file), "three");
    assert_eq!(private_dir::read_private(&dir), "");
}

#[test]
fn a_tool_is_run_with_the_given_environment() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    let dir = scratch.path();
    assert!(kit_base::exec::have("git", &dir, &env) && !kit_base::exec::have("no-such-tool-here", &dir, &env));
    let failed = kit_base::exec::git_try(&["rev-parse", "--verify", "nothing"], &dir, &env);
    assert!(!failed.ok && !failed.out.is_empty());
    assert_eq!(kit_base::exec::run_status("git", &["no-such-command"], &dir, &env).code, 1);
    assert_eq!(kit_base::exec::run_status("no-such-tool-here", &[], &dir, &env).code, 1);
    let me = kit_base::process_info::process_info(std::process::id(), &dir, &env).expect("this process");
    assert!(me.command.contains("files") && me.parent_pid.is_some(), "{me:?}");
    let short = "C:/PROGRA~1/no/such";
    if cfg!(windows) {
        assert!(short_names::expand_short_names(short).ends_with("/no/such"));
    }
    assert_eq!(short_names::expand_short_names("a/b"), "a/b");
}
