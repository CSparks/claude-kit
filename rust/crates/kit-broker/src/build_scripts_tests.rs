use super::*;
use crate::scratch::Scratch;

fn scripts() -> Scratch {
    let dir = Scratch::new("build-scripts");
    for (name, text) in [
        ("build.sh", "#!/usr/bin/env bash\nset -e\nexport RUSTFLAGS=-g\ncargo build --release\n"),
        ("tools/outer.sh", "echo starting\nbash inner.sh\n"),
        ("tools/inner.sh", "if ! cargo check; then exit 1; fi\n"),
        ("run", "#!/bin/sh\nRUST_LOG=info cargo test\n"),
        ("b.ps1", "Set-Location rust\ncargo build\n"),
        ("b.cmd", "@echo off\r\ncall cargo build\r\n"),
        ("shelled.mjs", "import { execSync } from 'node:child_process';\nexecSync('cargo build');\n"),
        ("spawned.mjs", "import { spawnSync } from 'node:child_process';\nspawnSync('cargo', ['build']);\n"),
        ("plain.sh", "# cargo build would go here\necho \"run cargo build\"\nls\n"),
        ("full.sh", "/c/Users/x/.cargo/bin/cargo.exe build\n"),
        ("package.json", r#"{"scripts":{"native":"cargo build -p app","viaScript":"bash build.sh","lint":"eslint ."}}"#),
    ] {
        dir.write(name, text);
    }
    dir
}

#[test]
fn a_script_that_builds_counts_however_it_is_started() {
    let (dir, env) = (scripts(), Env::from_process());
    let absolute = format!("bash {}", dir.path("build.sh").replace('\\', "/"));
    for command in [
        "bash build.sh", "sh ./build.sh --fast", "./build.sh", "source build.sh", ". ./build.sh", "./run",
        "FOO=1 bash build.sh | tail -5", "cd tools && bash outer.sh", "bash tools/outer.sh", "bash -c \"bash build.sh\"",
        absolute.as_str(), "npm run native", "npm run viaScript", "pnpm native", "node shelled.mjs",
        "time cargo build", "env FOO=1 cargo build", "nice -n 5 cargo build", "timeout 600 cargo test",
        "RUSTFLAGS=\"-C target-cpu=native\" cargo build", ".\\b.ps1", "& .\\b.ps1", "pwsh -File b.ps1",
        "powershell -ExecutionPolicy Bypass -File .\\b.ps1", "cmd /c b.cmd", ".\\b.cmd",
    ] {
        assert!(script_starts_build(command, &dir.root(), &env), "{command}");
    }
}

#[test]
fn a_command_that_starts_no_catchable_build_does_not() {
    let (dir, env) = (scripts(), Env::from_process());
    for command in [
        "bash plain.sh", "bash full.sh", "bash missing.sh", "cat build.sh", "q code cargo --dir build.sh", "npm run lint",
        "npm run absent", "npm install", "ls -la", "node -e \"1\"", "time ls", "timeout 5 /c/x/cargo.exe build",
        "echo \"timeout 5 cargo build\"",
    ] {
        assert!(!script_starts_build(command, &dir.root(), &env), "{command}");
    }
    assert_eq!(script_starts_build("node spawned.mjs", &dir.root(), &env), !env.is_windows());
}
