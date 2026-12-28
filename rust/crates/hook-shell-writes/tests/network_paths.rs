//! A share or device path a command names is never asked about: asking would reach the other machine before the call was
//! approved (KIT-T2506).

use std::cell::RefCell;

use hook_shell_writes::rewrites::{read, root_of, Disk, Line};
use kit_base::jspath::Style;
use kit_base::local_path::is_local;
use kit_base::Env;

#[derive(Default)]
struct Watched(RefCell<Vec<String>>);

impl Disk for Watched {
    fn is_dir(&self, path: &str) -> bool {
        self.0.borrow_mut().push(path.to_string());
        true
    }

    fn root_of(&self, path: &str, _: &Env) -> String {
        self.0.borrow_mut().push(path.to_string());
        path.to_string()
    }
}

const HERE: &str = if cfg!(windows) { "C:/work/game" } else { "/work/game" };

fn seen(shell: &str, cwd: &str, command: &str) -> (Vec<String>, hook_shell_writes::rewrites::Rewrites) {
    let disk = Watched::default();
    let env = Env::empty(cfg!(windows));
    let found = read(&Line { command, shell, cwd, kit_root: "", env: &env, disk: &disk });
    (disk.0.into_inner(), found)
}

#[test]
fn no_probe_is_made_of_a_share_or_device_path() {
    let cases = [
        ("bash", HERE, "git -C //host/share pull"),
        ("powershell", HERE, r"git -C \\host\share pull"),
        ("powershell", HERE, r"git -C \\?\C:\repo checkout -- a.rs"),
        ("powershell", HERE, r"cd \\host\share; git pull"),
        ("bash", HERE, "cd //host/share && cargo fmt"),
        ("powershell", HERE, r"cargo fmt --manifest-path \\host\share\Cargo.toml"),
        ("powershell", HERE, r"rustfmt \\.\pipe\a.rs"),
        ("powershell", r"\\host\share\repo", "git pull"),
        ("bash", "//host/share/repo", "bash -c 'git stash'"),
    ];
    for (shell, cwd, command) in cases {
        let (asked, found) = seen(shell, cwd, command);
        let remote: Vec<&String> = asked.iter().filter(|path| !is_local(path, Style::native())).collect();
        assert!(remote.is_empty(), "{command}: asked about {remote:?}");
        assert!(found.trees.iter().all(|tree| is_local(&tree.root, Style::native())), "{command}: {found:?}");
        assert!(found.unknown.is_some(), "{command}: not counted: {found:?}");
    }
}

#[test]
fn a_local_path_is_asked_and_the_work_tree_of_a_share_is_not() {
    let (asked, found) = seen("bash", HERE, "git pull");
    assert!(!asked.is_empty() && found.trees.len() == 1, "{asked:?} {found:?}");
    let disk = Watched::default();
    assert_eq!(root_of(&disk, "//host/share/repo", &Env::empty(cfg!(windows))), None);
    assert!(disk.0.borrow().is_empty());
}
