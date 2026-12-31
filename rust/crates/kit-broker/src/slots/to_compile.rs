//! The dependencies a cargo command still has to compile into its target folder (scripts/broker/to-compile.mjs). A
//! dependency is compiled when the profile's `deps` folder holds an artifact under its library name: code (rlib or a
//! dynamic library) for a command that generates code, metadata too for one that only checks.

use std::collections::HashSet;

use kit_base::jspath::{self, Style};
use kit_base::Env;

use super::cargo_build_kinds::built_kinds;
use super::cargo_metadata_read::{read_platform_metadata, workspace_args};
use super::cargo_scope_dirs::{dependency_libs, selection};

const METADATA_ONLY: [&str; 3] = ["check", "clippy", "doc"];
const CODE: [&str; 4] = ["rlib", "dll", "so", "dylib"];
const METADATA: &str = "rmeta";

/// The value of `--name value` or `--name=value`, cargo's own flags only.
fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut own = args.iter().take_while(|a| *a != "--");
    while let Some(arg) = own.next() {
        if arg == name {
            return own.next().map(String::as_str);
        }
        if let Some(value) = arg.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')) {
            return Some(value);
        }
    }
    None
}

pub fn profile_dir<'a>(args: &'a [String], sub: &str) -> &'a str {
    let has = |flag: &str| args.iter().take_while(|a| *a != "--").any(|a| a == flag);
    match flag(args, "--profile") {
        _ if has("--release") || has("-r") => "release",
        Some("dev" | "test") => "debug",
        Some("release" | "bench") => "release",
        Some(named) => named,
        None if matches!(sub, "bench" | "install") && !has("--debug") => "release",
        None => "debug",
    }
}

/// The library names that have a usable artifact in the folders this command writes dependencies to.
fn compiled(args: &[String], target_dir: &str, sub: &str) -> HashSet<String> {
    let metadata_only = METADATA_ONLY.contains(&sub);
    let join = |parts: &[&str]| jspath::join(Style::native(), parts);
    let profile = profile_dir(args, sub);
    let mut folders = vec![join(&[target_dir, profile, "deps"])];
    if let Some(triple) = flag(args, "--target") {
        folders.push(join(&[target_dir, triple, profile, "deps"]));
    }
    let mut names = HashSet::new();
    for entry in folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let Some((stem, extension)) = file.rsplit_once('.') else { continue };
        if !(CODE.contains(&extension) || metadata_only && extension == METADATA) {
            continue;
        }
        let Some((name, _)) = stem.rsplit_once('-') else { continue };
        names.insert(name.strip_prefix("lib").unwrap_or(name).to_string());
        names.insert(name.to_string());
    }
    names
}

/// How many dependencies of the command `args` (its subcommand `sub`) have nothing compiled in `target_dir`; 0 when the
/// metadata cannot be read.
pub fn missing_dependencies(args: &[String], sub: &str, target_dir: &str, cwd: &str, cargo: &str, env: &Env) -> usize {
    if target_dir.is_empty() {
        return 0;
    }
    // Another platform's packages are never built, so they would count as missing for ever.
    let Some(meta) = read_platform_metadata(args, cwd, cargo, env) else { return 0 };
    let wanted = dependency_libs(&meta,&selection(args), &workspace_args(args, cwd).cwd, &built_kinds(args));
    let found = compiled(args, target_dir, sub);
    wanted.iter().filter(|name| !found.contains(*name)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benches_count_dependencies_from_the_selected_profile() {
        for (line, expected) in [("bench", "release"), ("bench --profile dev", "debug"), ("bench --profile=custom", "custom")] {
            let args = line.split_whitespace().map(str::to_string).collect::<Vec<_>>();
            assert_eq!(profile_dir(&args, "bench"), expected, "{line}");
        }
    }
}
