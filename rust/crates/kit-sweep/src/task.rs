//! The daily job that sweeps every build folder: a task of the Windows Task Scheduler or an agent of macOS's launchd, at 3:30.
//! It runs the published copy's `kit-build sweep --nightly`, whichever copy is in use that night.

use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_base::runtime_path::runtime_current;
use kit_base::Env;
use kit_broker::builds::schedule::{launchd_plist, LAUNCHD_LABEL, TASK_NAME};

use crate::command::NIGHTLY;

const HOUR: u32 = 3;
const MINUTE: u32 = 30;
const TIME_LIMIT_HOURS: u32 = 6;
const PROGRAM: &str = if cfg!(windows) { "bin/kit-build.exe" } else { "bin/kit-build" };
const SWEEP: &str = "sweep";
const PROGRAM_ENV: &str = "KIT_SWEEP_PROGRAM";

/// The scheduler gives a program a console window; under a headless console host there is none. The path comes by a variable,
/// so nothing in it is read as script.
fn action() -> String {
    format!(r#"New-ScheduledTaskAction -Execute 'conhost.exe' -Argument ('--headless "' + $env:{PROGRAM_ENV} + '" {SWEEP} {NIGHTLY}')"#)
}

/// The task starts late when its hour was missed, and on battery too.
fn registration() -> String {
    let action = action();
    format!(
        "$ErrorActionPreference = 'Stop'
$action = {action}
$trigger = New-ScheduledTaskTrigger -Daily -At '{HOUR}:{MINUTE}'
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Hours {TIME_LIMIT_HOURS})
Register-ScheduledTask -TaskName '{TASK_NAME}' -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
(Get-ScheduledTaskInfo -TaskName '{TASK_NAME}').NextRunTime.ToString('s')"
    )
}

fn plist(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{LAUNCHD_LABEL}</string>
<key>ProgramArguments</key><array><string>{program}</string><string>{SWEEP}</string><string>{NIGHTLY}</string></array>
<key>StartCalendarInterval</key><dict><key>Hour</key><integer>{HOUR}</integer><key>Minute</key><integer>{MINUTE}</integer></dict>
</dict></plist>
"#
    )
}

fn run(program: &str, args: &[&str], cwd: &str, env: &Env) -> Result<String, String> {
    let ran = run_program(&Program { program, args, cwd, env, stdin: None, limit_ms: None });
    match ran.succeeded() {
        true => Ok(String::from_utf8_lossy(&ran.stdout).trim().to_string()),
        false => Err(format!("{program}: {}", String::from_utf8_lossy(&ran.stderr).trim())),
    }
}

fn powershell(script: &str, cwd: &str, env: &Env) -> Result<String, String> {
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", script], cwd, env)
}

/// Sets the job up, over an earlier one of its name; gives what to say.
pub fn install(cwd: &str, env: &Env) -> Result<String, String> {
    let current = runtime_current(env);
    if current.is_empty() {
        return Err("no published copy of the kit to run every night".to_string());
    }
    let program = jspath::join(Style::native(), &[&current, PROGRAM]);
    if !std::path::Path::new(&program).exists() {
        return Err(format!("the published copy holds no {program}"));
    }
    if cfg!(windows) {
        let mut env = env.clone();
        env.set(PROGRAM_ENV, &program);
        return powershell(&registration(), cwd, &env).map(|next| format!("installed scheduled task \"{TASK_NAME}\"; next run {next}"));
    }
    if !cfg!(target_os = "macos") {
        return Err(format!("no scheduler support here; run `{program} {SWEEP} {NIGHTLY}` from cron every day at {HOUR}:{MINUTE}"));
    }
    let file = launchd_plist(env);
    let folder = jspath::dirname(Style::native(), &file);
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, plist(&program))).map_err(|why| format!("{file}: {why}"))?;
    // A job already loaded keeps its old schedule until it is unloaded; one that was not loaded refuses.
    let _ = run("launchctl", &["unload", &file], cwd, env);
    run("launchctl", &["load", "-w", &file], cwd, env).map(|_| format!("installed launchd agent \"{LAUNCHD_LABEL}\"; every day at {HOUR}:{MINUTE}"))
}

/// Takes the job away; gives what to say.
pub fn uninstall(cwd: &str, env: &Env) -> Result<String, String> {
    if cfg!(windows) {
        powershell(&format!("Unregister-ScheduledTask -TaskName '{TASK_NAME}' -Confirm:$false -ErrorAction Stop"), cwd, env)?;
        return Ok("scheduled task removed".to_string());
    }
    let file = launchd_plist(env);
    if !std::path::Path::new(&file).exists() {
        return Ok("no scheduled task to remove".to_string());
    }
    run("launchctl", &["unload", &file], cwd, env)?;
    std::fs::remove_file(&file).map(|()| "scheduled task removed".to_string()).map_err(|why| format!("{file}: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asks the scheduler for the action alone, which registers nothing.
    #[cfg(windows)]
    #[test]
    fn the_task_runs_the_published_program_without_a_window() {
        let mut env = Env::from_process();
        env.set(PROGRAM_ENV, r"C:\Users\A 'B' $c\current\bin\kit-build.exe");
        let made = powershell(&format!("$action = {}; $action.Execute + ' ' + $action.Arguments", action()), ".", &env).unwrap();
        assert_eq!(made, r#"conhost.exe --headless "C:\Users\A 'B' $c\current\bin\kit-build.exe" sweep --nightly"#);
        let whole = registration();
        assert!(whole.contains("-Daily -At '3:30'") && whole.contains("-StartWhenAvailable") && whole.contains(&action()), "{whole}");
    }

    #[test]
    fn the_launchd_agent_names_its_program_as_text() {
        let plist = plist("/Users/a&b/bin/kit-build");
        assert!(plist.contains("<string>/Users/a&amp;b/bin/kit-build</string><string>sweep</string><string>--nightly</string>"), "{plist}");
        assert!(plist.contains("<key>Hour</key><integer>3</integer><key>Minute</key><integer>30</integer>"), "{plist}");
    }

    #[test]
    fn nothing_is_installed_without_a_published_program() {
        let env = Env::from_pairs([("CLAUDE_KIT_RUNTIME", "/no/such/runtime")]);
        assert!(install(".", &env).unwrap_err().contains("no published copy"));
    }
}
