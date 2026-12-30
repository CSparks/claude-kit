//! A build folder that cargo itself made: the sweep and the JavaScript one choose the same files of it, exactly those go, and
//! cargo builds the project again from what is left.
#![cfg(windows)]

mod support;

use kit_base::start;
use kit_sweep::stat::{entries, exists, join};
use serde_json::{json, Value};
use support::World;

const CARGO: &str = env!("CARGO");

fn cargo(world: &World, words: &[&str]) {
    let mut cargo = start::hidden(CARGO);
    // The variables this test's own cargo set are not the project's.
    let own = ["CARGO", "RUSTC", "RUSTUP_TOOLCHAIN", "RUSTFLAGS"];
    let env = world.env.iter().filter(|(name, _)| !own.iter().any(|start| name.to_uppercase().starts_with(start)) || name.eq_ignore_ascii_case("CARGO_HOME"));
    let out = cargo.args(words).arg("--offline").current_dir(world.at("app")).env_clear().envs(env).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn make(world: &World) {
    world.write("app/Cargo.toml", "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\nbuild = \"build.rs\"\n\n[dependencies]\ntool = { path = \"tool\" }\n");
    world.write("app/build.rs", "fn main() {\n    println!(\"cargo:rerun-if-changed=build.rs\");\n}\n");
    world.write("app/src/lib.rs", "pub fn twice(n: u32) -> u32 {\n    tool::add(n, n)\n}\n");
    world.write("app/src/main.rs", "fn main() {\n    println!(\"{}\", app::twice(2));\n}\n");
    world.write("app/tests/adds.rs", "#[test]\nfn adds() {\n    assert_eq!(app::twice(2), 4);\n}\n");
    world.write("app/examples/shown.rs", "fn main() {}\n");
    world.write("app/tool/Cargo.toml", "[package]\nname = \"tool\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    world.write("app/tool/src/lib.rs", "pub fn add(a: u32, b: u32) -> u32 {\n    a + b\n}\n");
    cargo(world, &["build", "--all-targets"]);
}

/// Every file and folder of cargo's gets an age of its own, by its hash, so that the order of use decides.
fn age(world: &World, dir: &str, place: &mut usize) {
    for entry in entries(dir) {
        let path = join(dir, &entry.name);
        *place += 1;
        let days = 3.5 + (*place * 7 % 20) as f64;
        if entry.is_dir {
            age(world, &path, place);
        }
        world.age(&path, days, days);
    }
}

fn paths(receipt: &Value) -> Vec<(String, Vec<String>)> {
    let text = |value: &Value| value.as_str().unwrap().to_string();
    receipt["drives"][0]["items"].as_array().unwrap().iter().map(|item| (text(&item["reason"]), item["paths"].as_array().unwrap().iter().map(text).collect())).collect()
}

#[test]
fn both_choose_the_same_files_and_cargo_builds_again_from_the_rest() {
    let world = World::new("cargo");
    make(&world);
    let debug = world.at("app/target/debug");
    age(&world, &debug, &mut 0);
    let root = world.at("");
    let output = |receipt: &Value| receipt["drives"][0]["output"].as_u64().unwrap() as f64;
    world.limits(1.0, json!({}));
    let whole = output(&world.new_side(&[&root, "--dry-run", "--json"]));
    for share in [0.0, 0.3, 0.7] {
        world.limits((whole * share).max(1.0), json!({}));
        let new = world.new_side(&[&root, "--dry-run", "--json"]);
        let old = world.old_side(&[&root, "--dry-run", "--json"]);
        assert!(!paths(&new).is_empty());
        assert_eq!((paths(&new), output(&new)), (paths(&old), output(&old)), "a cap of {share} of what is there");
    }
    let chosen = paths(&world.new_side(&[&root, "--dry-run", "--json"]));
    let before = world.left();
    let receipt = world.new_side(&[&root, "--json"]);
    assert_eq!((receipt["removed"].as_u64(), receipt["failed"].as_u64()), (Some(chosen.len() as u64), Some(0)));
    let left = world.left();
    let named: Vec<String> = chosen.iter().flat_map(|(_, paths)| paths.iter().cloned()).collect();
    assert!(named.iter().all(|path| !exists(path)));
    let slashed = root.replace('\\', "/");
    let gone = before.iter().filter(|name| left.binary_search(name).is_err()).map(|name| format!("{}/{name}", slashed.trim_end_matches('/')));
    for path in gone {
        assert!(named.iter().any(|item| path == *item || path.starts_with(&format!("{item}/"))), "{path} was not chosen");
    }
    cargo(&world, &["build", "--all-targets"]);
    cargo(&world, &["test", "-q"]);
}
