//! A folder on another machine belongs to no repo, store or project: nothing there is asked, and git is not started in it.

mod common;

use std::time::{Duration, Instant};

use common::{git, init_repo, Scratch};
use kit_base::repo_fs::{holder_of, repo_top, Holder};
use kit_base::repo_git::{self, Outside};
use kit_base::{paths, Env};

const FAR: &str = "//kit-no-such-host.invalid/share";
/// Asking for a host that does not exist takes seconds.
const NOTHING_ASKED: Duration = Duration::from_millis(1500);

#[test]
fn a_folder_of_another_machine_belongs_to_nothing() {
    let mut sent_elsewhere = Env::from_process();
    sent_elsewhere.set("GIT_CEILING_DIRECTORIES", "none");
    let start = Instant::now();
    for far in [FAR.to_string(), format!("{FAR}/a/b"), r"\\kit-no-such-host.invalid\share\a".to_string(), format!(r"\\?\UNC\{}\a", &FAR[2..])] {
        for env in [Env::from_process(), sent_elsewhere.clone()] {
            let file = format!("{far}/x.rs");
            assert_eq!((paths::git_root(&far, &env), paths::git_root_of_file(&file, &env)), (String::new(), String::new()), "{far}");
            assert!(paths::git_root_of_file_checked(&file, &env).is_err(), "it cannot be told: {far}");
            assert!(paths::store_root(&far).is_none() && !paths::adopted(&far) && paths::central_data_root(&far, &env).is_none(), "{far}");
            assert_eq!((paths::project_root(&far), paths::superproject_of(&far, &env)), (far.clone(), String::new()));
            assert_eq!(env.starts(), 0, "{far}");
        }
    }
    assert!(start.elapsed() < NOTHING_ASKED, "{:?}", start.elapsed());
}

/// A cloned repo can hold a `.git` file or a `commondir` that names any folder.
#[test]
fn a_git_folder_a_file_names_on_another_machine_is_not_read() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    scratch.write("pointed/.git", &format!("gitdir: {FAR}/git\n"));
    let repo = scratch.folder("shared");
    init_repo(&repo);
    assert_eq!(repo_top(&repo, &env), Some(git(&repo, &["rev-parse", "--show-toplevel"])));
    scratch.folder("shared/below");
    scratch.write("shared/.git/commondir",&format!("{FAR}/git\n"));
    let start = Instant::now();
    for place in [scratch.at("pointed"), repo, scratch.at("shared/below")] {
        let file = format!("{place}/x.rs");
        assert_eq!((repo_top(&place, &env), paths::git_root(&place, &env)), (Some(String::new()), String::new()), "{place}");
        assert!(paths::git_root_of_file_checked(&file, &env).is_err(), "it cannot be told: {place}");
    }
    assert_eq!(env.starts(), 0, "git follows such a pointer itself");
    assert!(start.elapsed() < NOTHING_ASKED, "{:?}", start.elapsed());
}

/// Git passes over a `.git` it does not accept and looks further up; a repo can hold the files of a bare one.
#[test]
fn a_repository_git_would_find_by_itself_is_not_asked() {
    let scratch = Scratch::new();
    let mut env = Env::from_process();
    scratch.write("pointed/.git", &format!("gitdir: {FAR}/git\n"));
    scratch.folder("pointed/nested/.git");
    let repo = scratch.folder("repo");
    init_repo(&repo);
    scratch.write("repo/bare/HEAD", "ref: refs/heads/main\n");
    scratch.write("repo/bare/commondir", &format!("{FAR}/git\n"));
    scratch.write("repo/bare/objects/kept", "");
    scratch.write("repo/bare/refs/kept", "");
    git(&repo, &["add", "bare"]);
    git(&repo, &["commit", "-qm", "a bare layout"]);
    assert_eq!(git(&repo, &["ls-files"]).lines().count(), 4);
    let start = Instant::now();
    for place in ["pointed/nested", "repo/bare", "repo/bare/refs"].map(|name| scratch.at(name)) {
        assert_eq!(holder_of(&place), Holder::Refused, "{place}");
        assert_eq!(repo_git::run(&place, &["status"], None, None, &env, &[]).err(), Some(Outside::Refused), "{place}");
    }
    assert_eq!(paths::git_root(&scratch.at("pointed/nested"), &env), "");
    assert_eq!(paths::superproject_of(&scratch.at("pointed/nested/below"), &env), "");
    // What GIT_DIR names is judged as a `.git` is, and its companions with it.
    let git_dir = scratch.at("repo/.git");
    let bare = scratch.at("repo/bare");
    let pointer = scratch.at("pointed/.git");
    let far = format!("{FAR}/git");
    for (name, value) in [("GIT_DIR", far.as_str()), ("GIT_DIR", &pointer), ("GIT_DIR", &bare), ("GIT_COMMON_DIR", &far), ("GIT_WORK_TREE", &far)] {
        env = env.git_by_folder();
        env.set("GIT_DIR", &git_dir);
        env.set(name, value);
        assert_eq!(paths::git_root(&repo, &env), "", "{name}={value}");
        assert!(paths::git_root_of_file_checked(&format!("{repo}/x.rs"), &env).is_err(), "{name}={value}");
    }
    assert_eq!(env.starts(), 0);
    assert!(start.elapsed() < NOTHING_ASKED, "{:?}", start.elapsed());
}

#[test]
fn a_git_dir_that_is_a_file_is_followed_to_a_local_repository() {
    let scratch = Scratch::new();
    let main = scratch.folder("main");
    init_repo(&main);
    let mut env = Env::from_process();
    env.set("GIT_DIR", &scratch.write("pointer", "gitdir: main/.git\n"));
    assert_eq!(paths::git_root(&main, &env), git(&main, &["rev-parse", "--show-toplevel"]));
    assert_eq!(env.starts(), 1);
}

/// A repository's settings can name a share as its work tree: in its own file, in the one of a work tree, through an include.
#[test]
fn a_work_tree_on_another_machine_is_never_used() {
    let scratch = Scratch::new();
    let far = format!("[core]\n\tworktree = {FAR}\n");
    let settings = scratch.write("extra.cfg", &far).replace('\\', "/");
    let kinds = ["config", "config.worktree", "include"];
    for kind in kinds {
        let repo = scratch.folder(kind);
        init_repo(&repo);
        scratch.folder(&format!("{kind}/below/.git"));
        scratch.write(&format!("{kind}/new.txt"), "x");
        match kind {
            "config" => drop(git(&repo, &["config", "core.worktree", FAR])),
            "config.worktree" => {
                git(&repo, &["config", "extensions.worktreeConfig", "true"]);
                scratch.write("config.worktree/.git/config.worktree", &far);
            }
            _ => drop(git(&repo, &["config", "include.path", &settings])),
        }
        println!("{kind}: git alone says {:?}", git(&repo, &["rev-parse", "--show-toplevel"]));
    }
    assert_eq!(git(&scratch.at("config"), &["rev-parse", "--show-toplevel"]), FAR, "git alone goes there");
    let env = Env::from_process();
    let start = Instant::now();
    for kind in kinds {
        let repo = scratch.at(kind);
        let top = repo.replace('\\', "/");
        let answer = |args: &[&str]| {
            let ran = repo_git::run(&repo, args, None, None, &env, &[]).expect("a repo");
            assert!(ran.succeeded(), "{kind} {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
            String::from_utf8_lossy(&ran.stdout).trim().to_string()
        };
        assert_eq!(answer(&["rev-parse", "--show-toplevel"]), top, "{kind}");
        assert_eq!(answer(&["status", "--porcelain"]), "?? new.txt", "{kind}");
        assert_eq!(paths::git_root(&scratch.at(&format!("{kind}/below")), &env), top, "{kind}");
        let mut pointed = env.clone();
        pointed.set("GIT_DIR", &format!("{repo}/.git"));
        assert_eq!(paths::git_root(&repo, &pointed), top, "{kind}");
        assert_eq!(paths::superproject_of(&scratch.at(&format!("{kind}/below")), &env), "", "{kind}");
        // The owner is still asked for.
        pointed = env.clone();
        pointed.set("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
        let ran = repo_git::run(&repo, &["status"], None, None, &pointed, &[]).expect("it is started");
        assert!(!ran.succeeded() && String::from_utf8_lossy(&ran.stderr).contains("dubious ownership"), "{kind}");
    }
    println!("{:?} for the gits of three repos", start.elapsed());
}

/// Another user's repository can name programs in its settings, so git refuses it, which is not to say there is none. The
/// folders' names hold what git says where there is none.
#[test]
fn a_repository_of_another_user_is_refused_and_no_name_makes_that_nothing() {
    let scratch = Scratch::new();
    let mut env = Env::from_process();
    let repo = scratch.folder("not a git repository");
    init_repo(&repo);
    // Only git tells a folder below a `.git` it does not accept.
    scratch.folder("not a git repository/below/.git");
    let below = scratch.at("not a git repository/below");
    let file = format!("{below}/x.rs");
    assert_eq!(paths::git_root_of_file_checked(&file, &env), Ok(git(&repo, &["rev-parse", "--show-toplevel"])));

    env.set("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
    let ran = repo_git::run(&below, &["status"], None, None, &env, &[]).expect("it is started");
    let said = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert!(!ran.succeeded() && said.contains("dubious ownership"), "{said}");
    let told = paths::git_root_of_file_checked(&file, &env);
    assert!(told.as_ref().is_err_and(|why| why.contains("dubious ownership")), "{told:?}");
    assert_eq!(paths::git_root(&below, &env), "");

    scratch.write("not a git repository/broken/.git", "gitdir: nowhere\n");
    assert!(paths::git_root_of_file_checked(&scratch.at("not a git repository/broken/x.rs"), &env).is_err());
    assert_eq!(paths::git_root_of_file_checked(&scratch.at("x.rs"), &env), Ok(String::new()));
}

#[test]
fn the_repo_around_a_submodule_is_found_some_folders_up() {
    let scratch = Scratch::new();
    let inner = scratch.folder("inner");
    let outer = scratch.folder("outer");
    for repo in [&inner, &outer] {
        init_repo(repo);
        git(repo, &["commit", "-qm", "one", "--allow-empty"]);
    }
    git(&outer, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", &inner, "libs/deep/inner"]);
    let submodule = scratch.at("outer/libs/deep/inner");
    let env = Env::from_process();
    assert_eq!(paths::superproject_of(&submodule, &env), git(&submodule, &["rev-parse", "--show-superproject-working-tree"]));
    assert_eq!(paths::superproject_of(&submodule, &env), git(&outer, &["rev-parse", "--show-toplevel"]));

    // A submodule names its own folder as its work tree.
    assert_ne!(git(&submodule, &["config", "core.worktree"]), "");
    scratch.write("outer/libs/deep/inner/new.txt", "x");
    for args in [&["rev-parse", "--show-toplevel"] as &[&str], &["status", "--porcelain"], &["log", "--format=%s"]] {
        let ran = repo_git::run(&submodule, args, None, None, &env, &[]).expect("a repo");
        assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), git(&submodule, args), "{args:?}");
        assert!(!ran.stdout.is_empty(), "{args:?}");
    }
    let plain = scratch.folder("outer/plain");
    init_repo(&plain);
    assert_eq!(paths::superproject_of(&plain, &env), "", "a repo its outer one does not list");
}

#[test]
fn the_judged_repository_answers_as_the_one_git_finds() {
    let scratch = Scratch::new();
    let main = scratch.folder("main");
    init_repo(&main);
    scratch.write("main/sub/kept.txt", "x");
    git(&main, &["add", "."]);
    git(&main, &["commit", "-qm", "one"]);
    let linked = scratch.at("linked");
    git(&main, &["worktree", "add", "-q", "--detach", &linked]);
    // An empty `.git` git passes over.
    scratch.folder("main/sub/.git");
    let mut env = Env::from_process();
    env.set("GIT_INDEX_FILE", &scratch.at("no-index"));
    for (place, top, below) in [(main.clone(), &main, ""), (scratch.at("main/sub"), &main, "sub"), (linked.clone(), &linked, ""), (scratch.at("linked/sub"), &linked, "sub")] {
        assert_eq!(repo_git::place_of(&place).expect("a repo").below, below);
        for args in [&["rev-parse", "--show-toplevel"] as &[&str], &["rev-parse", "HEAD"], &["ls-files"], &["status", "--porcelain"]] {
            let ran = repo_git::run(&place, args, None, None, &env, &[]).expect("a repo");
            assert!(ran.succeeded(), "{place} {args:?}: {}", String::from_utf8_lossy(&ran.stderr));
            assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), git(top, args), "{place} {args:?}");
        }
    }
    assert_eq!(repo_git::run(&scratch.at("."), &["status"], None, None, &env, &[]).err(), Some(Outside::NoRepo));
}

/// Windows opens `repo.` as `repo`: a check asked about a file named that way must still find the project.
#[cfg(windows)]
#[test]
fn a_folder_spelled_with_a_dot_at_its_end_is_the_same_folder() {
    let scratch = Scratch::new();
    let env = Env::from_process();
    let repo = scratch.folder("repo");
    init_repo(&repo);
    scratch.write("repo/.ai/config.yml", "ids:\n");
    let top = git(&repo, &["rev-parse", "--show-toplevel"]);
    for file in ["repo/new/a.rs", "repo./a.rs", "repo./new/a.rs"] {
        assert_eq!(paths::git_root_of_file(&scratch.at(file), &env), top, "{file}");
        assert!(paths::store_root(&scratch.at(file)).is_some(), "{file}");
    }
}
