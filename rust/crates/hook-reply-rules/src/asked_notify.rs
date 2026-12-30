//! An optional desktop notification when an answer to a recorded question is ready (hooks/lib/asked-notify.mjs). Off until
//! `asked notify on`. The notifier is detached and silent: a missing tool or a refusal never reaches the session.

use kit_base::detached::spawn_in;
use kit_base::Env;

use crate::asked_store::{read_config, Record};
use crate::js::first_units;

const TITLE: &str = "Answer ready";
const BODY_UNITS: usize = 140;
const TITLE_ENV: &str = "ASKED_TITLE";
const BODY_ENV: &str = "ASKED_BODY";
const BALLOON_MS: u32 = 8000;
/// The icon goes with its program, so that stays a little longer than the balloon.
const STAY_MS: u32 = BALLOON_MS + 1000;
const MAC_SCRIPT: &str = r#"display notification (system attribute "ASKED_BODY") with title (system attribute "ASKED_TITLE")"#;

fn windows_script() -> String {
    [
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing",
        "$n = New-Object System.Windows.Forms.NotifyIcon",
        "$n.Icon = [System.Drawing.SystemIcons]::Information",
        "$n.Visible = $true",
        &format!("$n.ShowBalloonTip({BALLOON_MS}, $env:{TITLE_ENV}, $env:{BODY_ENV}, [System.Windows.Forms.ToolTipIcon]::Info)"),
        &format!("Start-Sleep -Milliseconds {STAY_MS}"),
        "$n.Dispose()",
    ]
    .join("; ")
}

/// A balloon on Windows, `osascript` on macOS, `notify-send` elsewhere, started in `dir`.
pub fn desktop(dir: &str, title: &str, body: &str, env: &Env) {
    let mut env = env.clone();
    env.set(TITLE_ENV, title);
    env.set(BODY_ENV, body);
    let _ = if cfg!(windows) {
        spawn_in(dir, "powershell", &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &windows_script()], &env)
    } else if cfg!(target_os = "macos") {
        spawn_in(dir, "osascript", &["-e", MAC_SCRIPT], &env)
    } else {
        spawn_in(dir, "notify-send", &[title, body], &env)
    };
}

/// Has `notify` show the title and the question when notifications are on; tells whether they are.
pub fn answered(dir: &str, record: &Record, notify: impl FnOnce(&str, &str)) -> bool {
    let is_on = read_config(dir);
    if is_on {
        notify(TITLE, &first_units(&record.words, BODY_UNITS));
    }
    is_on
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asked_store::write_config;
    use hook_core::testing::TempDir;

    #[test]
    fn an_answer_is_told_only_when_that_is_turned_on() {
        let dir = TempDir::new("asked-notify");
        let dir = dir.path("store");
        let record = Record { words: "w".repeat(BODY_UNITS + 1), ..Record::default() };
        let mut told = Vec::new();
        assert!(!answered(&dir, &record, |title, body| told.push((title.to_string(), body.to_string()))));
        write_config(&dir, true).unwrap();
        assert!(answered(&dir, &record, |title, body| told.push((title.to_string(), body.to_string()))));
        assert_eq!(told, [(TITLE.to_string(), "w".repeat(BODY_UNITS))]);
    }
}
