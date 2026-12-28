//! How many cores a build asks for, and the folder it writes to (scripts/broker/build-width.mjs). A build of a few crates in
//! a folder that holds compiled dependencies can use about as many cores as it has crates; the rest stays free for builds
//! of other folders.

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use super::build_grant::MIN_ELASTIC_GRANT;
use crate::build_budget::BudgetConfig;

const WIDTH_ENV: &str = "CLAUDE_KIT_BUILD_WIDTH";
const FEW_CRATES: usize = 8;
const SMALL_MIN: i64 = MIN_ELASTIC_GRANT;
const SMALL_MAX: i64 = 6;
const PROFILES: [&str; 2] = ["debug", "release"];

/// `Full` asks for the whole width and knows no turns within a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Scope,
    Full,
}

pub fn width_mode(env: &Env, cfg: &BudgetConfig) -> Width {
    let named = env.get(WIDTH_ENV).unwrap_or("").to_lowercase();
    match named.as_str() {
        "full" => Width::Full,
        "scope" => Width::Scope,
        _ if cfg.width == "full" => Width::Full,
        _ => Width::Scope,
    }
}

/// True when the folder holds no compiled dependencies yet.
pub fn target_is_cold(target_dir: &str) -> bool {
    target_dir.is_empty() || !PROFILES.iter().any(|profile| Path::new(&jspath::join(Style::native(), &[target_dir, profile, "deps"])).exists())
}

/// The cores to ask for, never above `requested`. Callers leave an explicit `-j` as written.
pub fn width_for(requested: i64, crates: usize, cold: bool, width: Width) -> i64 {
    if width == Width::Full || cold || crates == 0 || crates > FEW_CRATES {
        return requested;
    }
    requested.min((crates as i64).clamp(SMALL_MIN, SMALL_MAX))
}

/// The target folder a cargo command line writes to; `of_metadata` when neither it nor the environment names one.
pub fn target_dir_of(args: &[String], env: &Env, of_metadata: &str, cwd: &str) -> String {
    let resolved = |path: &str| jspath::resolve(Style::native(), cwd, &[path]);
    let mut own = args.iter().take_while(|a| *a != "--");
    while let Some(arg) = own.next() {
        if arg == "--target-dir" {
            return resolved(own.next().map_or("", String::as_str));
        }
        if let Some(path) = arg.strip_prefix("--target-dir=") {
            return resolved(path);
        }
    }
    env.non_empty("CARGO_TARGET_DIR").map_or_else(|| of_metadata.to_string(), resolved)
}
