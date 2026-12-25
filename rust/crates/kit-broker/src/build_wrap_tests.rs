use super::*;
use crate::scratch::Scratch;

const SHIMS: &str = "C:\\kit\\bin\\build-shims";

fn shim(command: &str, tool: &str, writer: &str) -> Option<String> {
    let dir = Scratch::new("build-wrap");
    shimmed_command(command, tool, SHIMS, writer, &dir.root(), &Env::from_process())
}

#[test]
fn a_command_that_runs_a_build_tool_is_led_by_the_shims_and_kept_whole() {
    for command in ["cargo test -p x", "cd rust && cargo t | tail -5", "FOO=1 cargo-nextest run", "cargo-ndk -t arm64-v8a build", "bash -c \"cargo build\""] {
        let out = shim(command, "Bash", "").expect(command);
        assert!(out.contains(SHIM_MARK) && out.ends_with(command), "{out}");
    }
}

#[test]
fn the_writer_is_exported_in_each_shells_syntax_and_cannot_leave_its_quotes() {
    let bash = shim("cargo test", "Bash", "S1|agent-7").expect("bash");
    assert!(bash.starts_with("export CLAUDE_KIT_BUILD_WRITER='S1|agent-7'; export PATH=\""), "{bash}");
    let shell = shim("cargo build", "PowerShell", "S1|").expect("powershell");
    assert!(shell.starts_with("$env:CLAUDE_KIT_BUILD_WRITER = 'S1|'; $env:PATH = '"), "{shell}");
    assert!(shell.ends_with("build-shims;' + $env:PATH; cargo build"), "{shell}");
    assert!(!shim("cargo test", "Bash", "").expect("bare").contains(WRITER_ENV));
    assert!(!shim("cargo test", "Bash", "x'; rm -rf /; '").expect("hostile").contains("rm -rf /;"));
    assert_eq!(safe_writer("a\u{1F600}b c"), "a__b_c");
    assert_eq!(posix_path(SHIMS), "/c/kit/bin/build-shims");
}

/// A process listing that only names the build tools in its filter runs no build (KIT-T2288).
#[test]
fn a_process_listing_that_names_the_build_tools_takes_no_prefix() {
    let listing = concat!(
        "powershell -NoProfile -Command 'Get-CimInstance Win32_Processor | ForEach-Object LoadPercentage; ",
        "Get-CimInstance Win32_Process -Filter \"name=''node.exe'' or name=''cargo.exe'' or name=''rustc.exe''\" | ",
        "ForEach-Object { \"{0} {1}\" -f $_.ProcessId, ($_.CommandLine -replace \"^.{0,0}\",\"\") }'"
    );
    assert_eq!(shim(listing, "Bash", "S1|a"), None);
    assert_eq!(shim(listing, "PowerShell", "S1|a"), None);
}

#[test]
fn a_build_behind_joined_or_doubled_quotes_is_still_led_by_the_shims() {
    for command in [
        "bash -c 'car''go build'",
        "bash -c 'cargo'\" test\"",
        "cargo'.exe' build",
        "FOO='a b' cargo build",
        "powershell -Command '& ''cargo.exe'' build'",
        "powershell -Command 'cargo test'",
    ] {
        assert!(shim(command, "Bash", "").is_some(), "{command}");
    }
}

#[test]
fn a_builds_run_takes_the_writer_alone() {
    let run = "builds --run \"cargo test -p rg-graphics\" --out target/sky.txt";
    assert_eq!(shim(run, "Bash", "S1|a"), Some(format!("export CLAUDE_KIT_BUILD_WRITER='S1|a'; {run}")));
    assert_eq!(shim(run, "PowerShell", "S1|a"), Some(format!("$env:CLAUDE_KIT_BUILD_WRITER = 'S1|a'; {run}")));
    assert_eq!(shim(run, "Bash", ""), None);
    assert_eq!(shim("builds --result run-1", "Bash", "S1|a"), None);
}

#[test]
fn commands_that_build_nothing_and_broker_calls_are_left_alone() {
    for command in ["ls -la", "git status", "q code \"cargo test\"", "node scripts/broker/submit.mjs --test \"cargo t -p x\"", "node scripts/broker/wait.mjs abc"] {
        assert_eq!(shim(command, "Bash", ""), None, "{command}");
    }
    let once = shim("cargo check", "Bash", "").expect("first");
    assert_eq!(shim(&once, "Bash", ""), None);
}

/// Stands in for kit-shell's git-call reader.
fn git_words(text: &str, _: &str) -> usize {
    text.split_whitespace().filter(|w| w.trim_start_matches('"') == "git").count()
}

#[test]
fn a_build_chained_with_git_splits_into_two_calls() {
    let split = |command: &str| split_git_calls(command, "bash", git_words);
    let found = split("cd x && cargo test 2>&1 | tail -5 && git log -1").expect("split");
    assert_eq!(found.build.as_deref(), Some("cd x && cargo test 2>&1 | tail -5"));
    assert_eq!(found.git.as_deref(), Some("git log -1"));
    assert_eq!(split("bash -c \"git status; cargo check\"").expect("inside").build, None);
    assert_eq!(split("cargo check; ls target"), None);
}
