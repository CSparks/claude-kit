//! The command line of move-lines, read by the script and by the shell gates alike.

use kit_base::jspath::{resolve, Style};
use kit_base::Env;

use crate::move_lines_plan::{parse_ranges, MoveSpec};
use crate::shell_segments::to_path;

pub const USAGE: &str = "usage: move-lines [--append] [--dry-run] <source> <ranges>=<dest> [<ranges>=<dest> ...]";

#[derive(Debug, PartialEq, Eq)]
pub struct MoveArgs {
    pub source: String,
    pub specs: Vec<MoveSpec>,
    pub append: bool,
    pub dry_run: bool,
}

/// The source and every dest are absolute paths resolved against `cwd`; the error is the message move-lines prints.
pub fn parse_move_lines_args<S: AsRef<str>>(argv: &[S], cwd: &str, env: &Env) -> Result<MoveArgs, String> {
    let (flags, rest): (Vec<&str>, Vec<&str>) =
        argv.iter().map(AsRef::as_ref).partition(|a| *a == "--append" || *a == "--dry-run");
    let Some((source, spec_texts)) = rest.split_first().filter(|(s, specs)| !s.is_empty() && !specs.is_empty()) else {
        return Err(USAGE.to_string());
    };
    let absolute = |path: &str| resolve(Style::native(), cwd, &[&to_path(path, env)]);
    let spec = |text: &&str| {
        let parts = text.split_once('=').filter(|(ranges, dest)| !ranges.is_empty() && !dest.is_empty());
        let Some((ranges, dest)) = parts else {
            return Err(format!("bad spec '{text}': use <ranges>=<dest>, e.g. 10-120=src/part.cpp"));
        };
        Ok(MoveSpec { ranges: parse_ranges(ranges)?, dest: absolute(dest) })
    };
    let specs = spec_texts.iter().map(spec).collect::<Result<_, String>>()?;
    Ok(MoveArgs { source: absolute(source), specs, append: flags.contains(&"--append"), dry_run: flags.contains(&"--dry-run") })
}
