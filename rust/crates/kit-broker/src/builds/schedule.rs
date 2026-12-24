//! Whether the hourly build sweep is installed (`isScheduled` of scripts/build-sweep/schedule.mjs). Installing and
//! removing it stay JavaScript.

use std::process::{Command, Stdio};

use kit_base::jspath::{self, Style};
use kit_base::Env;

const TASK_NAME: &str = "claude-kit-build-sweep";
const LAUNCHD_PLIST: &str = "com.claude-kit.build-sweep.plist";

pub fn is_scheduled(env: &Env) -> bool {
    if let Some(forced) = env.get("CLAUDE_KIT_SWEEP_SCHEDULED") {
        return forced == "1";
    }
    if cfg!(windows) {
        let mut command = Command::new("schtasks");
        command.args(["/Query", "/TN", TASK_NAME]).env_clear().envs(env.iter());
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        return command.status().is_ok_and(|status| status.success());
    }
    cfg!(target_os = "macos")
        && std::path::Path::new(&jspath::join(Style::Posix, &[&env.home_dir(), "Library", "LaunchAgents", LAUNCHD_PLIST])).exists()
}
