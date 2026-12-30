use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use super::*;

struct Runtime(String);

impl Runtime {
    /// A runtime folder that holds a copy of each name.
    fn new(name: &str, copies: &[&str]) -> Runtime {
        let runtime = Runtime(jspath::slashed(&std::env::temp_dir().join(format!("kit link {name} {}", std::process::id())).to_string_lossy()));
        for copy in copies {
            fs::create_dir_all(runtime.path(copy)).unwrap();
            fs::write(runtime.path(&format!("{copy}/file")), copy).unwrap();
        }
        runtime
    }

    fn path(&self, name: &str) -> String {
        format!("{}/{name}", self.0)
    }

    fn leads_to(&self) -> String {
        fs::read_to_string(self.path("current/file")).unwrap_or_default()
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn whoever_reads_through_the_link_while_it_moves_always_finds_a_copy() {
    const MOVES: usize = 300;
    const NAMES: [&str; 2] = ["aaa1111", "bbb2222"];
    let runtime = Runtime::new("moves", &NAMES);
    let copies = NAMES.map(|name| runtime.path(name));
    point_at(&copies[0]).unwrap();
    let through = runtime.path("current/file");
    let is_over = AtomicBool::new(false);
    let read = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut seen = [0usize; NAMES.len()];
            while !is_over.load(Ordering::Relaxed) {
                let text = fs::read_to_string(&through).unwrap_or_else(|error| format!("{error}"));
                seen[NAMES.iter().position(|name| *name == text).unwrap_or_else(|| panic!("{text}"))] += 1;
            }
            seen
        });
        let moved = (0..MOVES).try_for_each(|turn| point_at(&copies[turn % copies.len()]));
        is_over.store(true, Ordering::Relaxed);
        moved.unwrap();
        reader.join().unwrap()
    });
    assert!(read.iter().all(|seen| *seen > 0), "{read:?}");
    assert_eq!(jspath::realpath(&runtime.path("current")), jspath::realpath(&copies[1]));
    assert_eq!(fs::read_dir(&runtime.0).unwrap().count(), 3, "nothing is left beside it");
}

#[test]
fn a_link_that_is_gone_or_leads_nowhere_is_put_back_by_a_published_copy_alone() {
    let runtime = Runtime::new("repair", &["aaa1111", "bbb2222", "claude-kit"]);
    repair(&runtime.path("claude-kit"));
    assert_eq!(runtime.leads_to(), "", "a checkout is no published copy");
    repair(&runtime.path("aaa1111"));
    assert_eq!(runtime.leads_to(), "aaa1111");
    repair(&runtime.path("bbb2222"));
    assert_eq!(runtime.leads_to(), "aaa1111", "a good link is left alone");
    fs::remove_dir_all(runtime.path("aaa1111")).unwrap();
    repair(&runtime.path("bbb2222"));
    assert_eq!(runtime.leads_to(), "bbb2222");
    assert!(point_at(&runtime.path("claude-kit")).is_err() && point_at(&runtime.path("ccc3333")).is_err());
}

#[test]
fn a_link_is_made_from_a_path_with_either_separator_and_never_over_what_is_there() {
    let runtime = Runtime::new("make", &["aaa1111"]);
    make(&runtime.path("shared"), &runtime.path("aaa1111")).unwrap();
    assert_eq!(fs::read_to_string(runtime.path("shared/file")).unwrap(), "aaa1111");
    assert!(make(&runtime.path("aaa1111"), &runtime.path("shared")).is_err());
    assert_eq!(fs::read_to_string(runtime.path("aaa1111/file")).unwrap(), "aaa1111");
}
