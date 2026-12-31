//! Whether the daily build sweep is installed. The sweep itself installs and removes it (kit-sweep `task`).

use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_base::Env;

pub const TASK_NAME: &str = "claude-kit-build-sweep";
pub const LAUNCHD_LABEL: &str = "com.claude-kit.build-sweep";

/// The file launchd reads the job from.
pub fn launchd_plist(env: &Env) -> String {
    jspath::join(Style::Posix, &[&env.home_dir(), "Library", "LaunchAgents", &format!("{LAUNCHD_LABEL}.plist")])
}

pub fn is_scheduled(env: &Env) -> bool {
    if let Some(forced) = env.get("CLAUDE_KIT_SWEEP_SCHEDULED") {
        return forced == "1";
    }
    if cfg!(windows) {
        let args = ["/Query", "/TN", TASK_NAME];
        return run_program(&Program { program: "schtasks", args: &args, cwd: ".", env, stdin: None, limit_ms: None }).succeeded();
    }
    cfg!(target_os = "macos") && std::path::Path::new(&launchd_plist(env)).exists()
}
