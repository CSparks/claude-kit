//! The one part of the build runner the hooks reach (scripts/broker/build-run.mjs): finding the real tool from outside
//! the kit's own shim folder. Running a build under the budget is the build command itself and stays JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::Env;

use super::shim_path;

/// The shim folder of the kit at `kit_root`.
pub fn shim_dir(kit_root: &str) -> String {
    jspath::join(Style::native(), &[kit_root, "bin", "build-shims"])
}

/// The real `tool` behind the shims of the kit at `kit_root`.
pub fn find_real(tool: &str, env: &Env, kit_root: &str, cwd: &str) -> Option<String> {
    shim_path::find_real(tool, env, Some(&shim_dir(kit_root)), cwd)
}
