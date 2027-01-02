//! The rules message of the main session, made from the kit's rule register (`kit_store::rules`) on every call.

use kit_base::Env;
use kit_store::rules::render::main_lines;
use kit_store::rules::Register;

pub const RULES_APART_ENV: &str = "CLAUDE_KIT_RULES_APART";

/// The message of the kit at `kit_root`. An `Err` says why the register cannot be read; the list is never partial.
pub fn rules_message(kit_root: &str) -> Result<String, String> {
    Ok(main_lines(&Register::read(kit_root)?).join("\n"))
}

/// The rules message carries the rules for this start.
pub fn rules_apart(env: &Env) -> bool {
    env.get(RULES_APART_ENV) == Some("1")
}

#[cfg(test)]
mod tests;
