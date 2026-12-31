//! PreToolUse (Bash|PowerShell): a CMake test program is run from a copy, never where the build put it
//! (hooks/test-exe-in-place-gate.mjs, KIT-T1802).
//!
//! A command that names no path and no `.exe` leaves before any file access. A program written into or deleted from
//! `target/debug` is judged by [`asked_writes`].

mod asked_writes;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::local_files::exists;
use kit_base::paths::{adopted, git_root, git_root_of_file_checked};
use kit_broker::slots::broker_dir::broker_dir;
use kit_broker::slots::wait_limits::{HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S};
use kit_shell::judges::in_place_test_runs::{in_place_test_runs, Run};
use kit_shell::shell_segments::shell_of_tool;
use kit_store::exclusions::{exclude_footer, path_excluded};

pub const CHECK: &dyn Check = &TestExeInPlace;

pub struct TestExeInPlace;

const ID: &str = "test-exe-in-place";
/// The permission modes that put no question on screen. The hooks module sends no mode before a call, and such a call is
/// taken to ask.
const ASKS_NOTHING: [&str; 2] = ["bypassPermissions", "dontAsk"];
const BUILD_RUNNER: &str = if cfg!(windows) { "kit-build.exe" } else { "kit-build" };

/// Every command that runs a program by path holds one of these.
fn names_a_program(command: &str) -> bool {
    command.contains(['/', '\\']) || command.as_bytes().windows(4).any(|part| part.eq_ignore_ascii_case(b".exe"))
}

/// What runs a program from a copy: the build runner of a published kit, else the script of a checkout without programs.
fn copy_runner(kit_root: &str) -> String {
    let program = jspath::join(Style::native(), &[kit_root, "bin", BUILD_RUNNER]);
    if exists(&program) { format!("\"{}\" run-copy", program.replace('\\', "/")) } else { format!("node \"{}/test-exe-copy.mjs\"", broker_dir(kit_root)) }
}

fn message(run: &Run, kit_root: &str, transcript: &str) -> String {
    let mut words = vec![copy_runner(kit_root), format!("\"{}\"", run.exe.replace('\\', "/"))];
    words.extend(run.args.iter().cloned());
    let copy_run = words.join(" ");
    let quoted = copy_run.replace('"', "\\\"");
    format!(
        "\nBLOCKED: {} is a CMake test program run in place ({ID}).\n  Windows keeps a running exe's file locked, so a long run stops every other writer's link of that target (LNK1168, LNK1104).\nRun a copy: it is made beside the exe (the same DLLs and exe-relative paths), runs with your arguments in your directory, is deleted\nwhen it ends and returns the test's exit code. Start it from the directory you would have run the exe from:\n  {copy_run}\nA run past about {MAX_FOREGROUND_WAIT_S} s is ONE call: builds --run \"{quoted}\" --out target/<file> --timeout {MAX_FOREGROUND_WAIT_S} --tool-timeout {HARNESS_FOREGROUND_S}\nA --list-tests, --help or --version call, a build, and a run of a copy pass.\n{}",
        run.word,
        exclude_footer(ID, transcript)
    )
}

impl Check for TestExeInPlace {
    fn name(&self) -> &'static str {
        "test-exe-in-place-gate"
    }

    fn check_id(&self) -> &'static str {
        ID
    }

    fn budget(&self) -> Budget {
        Budget::ORDINARY
    }

    fn run(&self, call: &Call) -> Verdict {
        let command = call.payload.command();
        if !names_a_program(command) {
            return Ok(Answer::pass());
        }
        if let Some(path) = asked_writes::written_program(command).filter(|_| !ASKS_NOTHING.contains(&call.payload.permission_mode())) {
            let root = git_root(&call.cwd, &call.env);
            if adopted(&root) && !path_excluded(&root, asked_writes::ID, &path.replace('\\', "/")) {
                return Ok(Answer::refuse(asked_writes::message(&path, &exclude_footer(asked_writes::ID, &call.transcript()))));
            }
        }
        for run in in_place_test_runs(command, &call.cwd, shell_of_tool(call.payload.tool_name()), &call.env) {
            let root = git_root_of_file_checked(&run.exe, &call.env)?;
            let exe = run.exe.replace('\\', "/");
            let relative = exe.strip_prefix(root.as_str()).map_or(exe.as_str(), |rest| rest.trim_start_matches('/'));
            if adopted(&root) && !path_excluded(&root, ID, relative) {
                return Ok(Answer::refuse(message(&run, &call.kit_root, &call.transcript())));
            }
        }
        Ok(Answer::pass())
    }
}
