//! Wires a framework submodule's pre-push gate and says so in one line of the pin block (framework-pin/hook-wiring.mjs,
//! KIT-T1300, KIT-T2230). `core.hooksPath` is set only in a submodule verified as the framework's, and never by two
//! session starts at once.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use hook_file_rules::push_hooks::{push_hook_status, wire_command, wire_push_hook, HookStatus};
use kit_base::jspath::{self, Style};
use kit_base::Env;

use crate::trust::{framework_trust, Trust};

const NOT_WIRED: &str = "!! pre-push gate NOT wired:";

/// The submodules being wired in this process.
static WIRING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The right to wire one submodule; dropping it gives it back.
struct Claim(String);

impl Claim {
    fn take(dir: &str) -> Option<Claim> {
        WIRING.lock().unwrap_or_else(PoisonError::into_inner).insert(dir.to_string()).then(|| Claim(dir.to_string()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        WIRING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

fn judged(root: &str, sub_path: &str, frameworks: &str, env: &Env) -> Result<String, String> {
    let dir = jspath::join(Style::native(), &[root, sub_path]);
    let (top, hook_dir) = match push_hook_status(&dir, env)? {
        HookStatus::Wired { .. } => return Ok("pre-push gate: wired".to_string()),
        HookStatus::Nothing => return Ok("pre-push gate: none tracked".to_string()),
        HookStatus::Unwired { top, hook_dir } => (top, hook_dir),
    };
    let skipped = format!("{hook_dir}/pre-push is tracked but git skips it, so a push goes out ungated.");
    match framework_trust(root, sub_path, frameworks, env) {
        Trust::Unlisted(checkout) => Ok(format!(
            "{NOT_WIRED} {skipped} The framework checkout {} is not listed as trusted; the maintainer lists it with registry-set.mjs trust-scripts.",
            serde_json::Value::String(checkout)
        )),
        Trust::Doubt(doubt) => Ok(format!(
            "{NOT_WIRED} {skipped} Its hooks are not verified as the framework's ({doubt}): review {hook_dir} before anything is wired."
        )),
        Trust::Trusted => {
            let Some(_claim) = Claim::take(&dir) else {
                return Ok("pre-push gate: being wired by another session start".to_string());
            };
            if wire_push_hook(&dir, env)? {
                return Ok("pre-push gate: wired (core.hooksPath set at this session start)".to_string());
            }
            Ok(format!("{NOT_WIRED} {skipped} Wire it: {}", wire_command(&top, hook_dir)?))
        }
    }
}

pub fn hook_wiring_line(root: &str, sub_path: &str, frameworks: &str, env: &Env) -> String {
    judged(root, sub_path, frameworks, env).unwrap_or_else(|error| format!("!! pre-push gate could not be checked ({error})"))
}

#[cfg(test)]
mod tests {
    use super::Claim;

    #[test]
    fn one_submodule_is_wired_by_one_caller_at_a_time() {
        let held = Claim::take("a/sub");
        assert!(held.is_some() && Claim::take("a/sub").is_none() && Claim::take("b/sub").is_some());
        drop(held);
        assert!(Claim::take("a/sub").is_some());
    }
}
