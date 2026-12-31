//! Both sweeps on a copy of a real build folder of this machine: every name, time and second name as cargo left it, the content
//! of large files left out. Asked for by hand, as it copies tens of thousands of files:
//! `KIT_SWEEP_REAL=<profile folder> cargo test -p kit-sweep --test real_folders -- --ignored`
#![cfg(windows)]

mod support;

use std::collections::HashMap;
use std::fs::{File, FileTimes};

use kit_sweep::stat::{entries, join, stat};
use serde_json::{json, Value};
use support::{settled, World};

/// A larger file is that many times smaller in the copy.
const SMALLER: u64 = 1000;
const KEPT_WHOLE: u64 = 4096;

/// Copies what lies in `from`, links left out; `seen` gives the copy of a file by its number.
fn copy(from: &str, to: &str, seen: &mut HashMap<u64, String>) -> u64 {
    std::fs::create_dir_all(to).unwrap();
    let mut bytes = 0;
    for entry in entries(from) {
        let (source, copied) = (join(from, &entry.name), join(to, &entry.name));
        let Some(found) = stat(&source).filter(|found| !found.is_link) else { continue };
        if found.is_dir {
            bytes += copy(&source, &copied, seen);
        } else if let Some(first) = seen.get(&found.id).filter(|_| found.links > 1) {
            std::fs::hard_link(first, &copied).unwrap();
        } else if found.size <= KEPT_WHOLE {
            if std::fs::copy(&source, &copied).is_err() {
                continue;
            }
            bytes += found.size;
        } else {
            File::create(&copied).unwrap().set_len(found.size / SMALLER).unwrap();
            bytes += found.size / SMALLER;
        }
        if found.links > 1 {
            seen.entry(found.id).or_insert_with(|| copied.clone());
        }
        let meta = std::fs::symlink_metadata(&source).unwrap();
        let times = FileTimes::new().set_modified(meta.modified().unwrap()).set_accessed(meta.accessed().unwrap());
        support::open_to_age(&copied).unwrap().set_times(times).unwrap();
    }
    bytes
}

#[test]
#[ignore = "copies a real build folder"]
fn both_choose_the_same_files_of_a_real_folder() {
    let real = std::env::var("KIT_SWEEP_REAL").expect("KIT_SWEEP_REAL names a profile folder");
    let world = World::new("real");
    for share in [0.5, 0.0] {
        let run = |is_ours: bool| -> (Value, Vec<String>, usize) {
            world.empty();
            world.a_crate("app");
            world.build_folder("app/target", "debug");
            let bytes = copy(&real, &world.at("app/target/debug"), &mut HashMap::new());
            world.limits((bytes as f64 * share).max(1.0), json!({}));
            let before = world.left().len();
            let words = [&world.at("") as &str, "--json"];
            let receipt = if is_ours { world.new_side(&words) } else { world.old_side(&words) };
            (settled(&receipt), world.left(), before)
        };
        let (old, new) = (run(false), run(true));
        assert_eq!(new.2, old.2, "the folder changed between the copies");
        assert_eq!(new.0["removed"], old.0["removed"]);
        assert!(new.1 == old.1, "the files left differ");
        assert_eq!(new.0, old.0, "the receipts");
        println!("{share}: {} of {} files and folders left, {} items removed by each", new.1.len(), new.2, new.0["removed"]);
    }
}
