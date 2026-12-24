use std::process::Command;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use serde_json::Value;

pub use hook_core::testing::TempDir;

pub const NOW_MS: i64 = 1_767_323_045_678;

pub fn kit_root() -> String {
    jspath::resolve(Style::native(), env!("CARGO_MANIFEST_DIR"), &["..", "..", ".."])
}

/// The process environment with the Claude home moved into the fixture.
pub fn env_in(dir: &TempDir) -> Env {
    let mut env = Env::from_process();
    env.set("CLAUDE_HOME", &dir.path("home"));
    env.set("CLAUDE_KIT_TRANSCRIPTS_BASE", &dir.path("projects"));
    env
}

/// Runs `body` in one node process as an async function of `(lib, input)`; `lib(path)` imports a file of the kit.
pub fn node(dir: &TempDir, env: &Env, body: &str, input: &Value) -> Value {
    let file = dir.write("node-input.json", &input.to_string());
    let script = format!(
        "import {{ readFileSync }} from 'node:fs'; import {{ join }} from 'node:path'; import {{ pathToFileURL }} from 'node:url'; \
         const lib = (p) => import(pathToFileURL(join(process.argv[1], p))); const input = JSON.parse(readFileSync(process.argv[2], 'utf8')); \
         const out = await (async () => {{ {body} }})(); process.stdout.write(JSON.stringify(out));"
    );
    let out = Command::new("node")
        .args(["--input-type=module", "-e", &script, &kit_root(), &file])
        .env_clear()
        .envs(env.iter())
        .output()
        .expect("node runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).expect("node prints JSON")
}

/// Git in a fixture folder with its own identity and no user configuration.
pub fn git(cwd: &str, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main", "-c", "protocol.file.allow=always", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?} in {cwd}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A repository holding one committed `f.rs`.
pub fn repo(dir: &str) -> String {
    std::fs::create_dir_all(dir).expect("fixture folder");
    git(dir, &["init", "-q"]);
    std::fs::write(jspath::join(Style::native(), &[dir, "f.rs"]), "fn f() {}\n").expect("fixture file");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "f"]);
    dir.to_string()
}
