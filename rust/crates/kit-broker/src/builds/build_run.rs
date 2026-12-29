//! The one part of the build runner the hooks reach (scripts/broker/build-run.mjs): finding the real tool from outside
//! the kit's own shim folder. Running a build under the budget is the build command itself and stays JavaScript.

use kit_base::jspath::{self, Style};
use kit_base::Env;

use super::shim_path;

const RUNTIME_DIR: &str = "claude-kit-runtime";
/// The link a publish moves, in one step, to the copy it made.
const CURRENT: &str = "current";

/// The shim folder of the kit at `kit_root`. For a published copy it is the one through `current`, so a command pasted
/// from a printed line runs the newest runner after a publish; a running build stays in the copy it started in.
pub fn shim_dir(kit_root: &str) -> String {
    let style = Style::native();
    let parent = jspath::dirname(style, kit_root);
    if jspath::basename(style, &parent) == RUNTIME_DIR {
        let linked = jspath::join(style, &[&parent, CURRENT, "bin", "build-shims"]);
        if std::path::Path::new(&linked).is_dir() {
            return linked;
        }
    }
    jspath::join(style, &[kit_root, "bin", "build-shims"])
}

/// The real `tool` behind the shims of the kit at `kit_root`.
pub fn find_real(tool: &str, env: &Env, kit_root: &str, cwd: &str) -> Option<String> {
    shim_path::find_real(tool, env, Some(&shim_dir(kit_root)), cwd)
}
