//! Whether the hourly build sweep is installed (`isScheduled` of scripts/build-sweep/schedule.mjs). Installing and
//! removing it stay JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_base::Env;

const TASK_NAME: &str = "claude-kit-build-sweep";
const LAUNCHD_PLIST: &str = "com.claude-kit.build-sweep.plist";

pub fn is_scheduled(env: &Env) -> bool {
    if let Some(forced) = env.get("CLAUDE_KIT_SWEEP_SCHEDULED") {
        return forced == "1";
    }
    if cfg!(windows) {
        let args = ["/Query", "/TN", TASK_NAME];
        return run_program(&Program { program: "schtasks", args: &args, cwd: ".", env, stdin: None, limit_ms: None }).succeeded();
    }
    cfg!(target_os = "macos")
        && std::path::Path::new(&jspath::join(Style::Posix, &[&env.home_dir(), "Library", "LaunchAgents", LAUNCHD_PLIST])).exists()
}
