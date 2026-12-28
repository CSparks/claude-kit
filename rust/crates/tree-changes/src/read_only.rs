//! Whether a Bash line is proven to read only, with a plain cargo build allowed beside the reads (KIT-D239). The proof
//! is a closed list: a line is proven when every part of it has a known form, and nothing else is. A line not proven is
//! judged as any command is, so this list never has to name a danger. It reads the text alone and asks the disk nothing.

mod cargo;
mod forms;
mod lex;
mod q;

use hook_core::Call;
use lex::Command;

/// [`only_reads`] of the shell command of one call; no PowerShell call is proven.
pub fn call_only_reads(call: &Call) -> bool {
    call.payload.tool_name() == "Bash" && only_reads(call.payload.command(), &call.kit_root, &call.env.home_dir())
}

/// `kit_root` and `home` say where the kit's own build prefix may point.
pub fn only_reads(line: &str, kit_root: &str, home: &str) -> bool {
    let line = line.trim();
    let (line, shimmed) = cargo::past_prefix(line, kit_root, home).map_or((line, false), |rest| (rest, true));
    // No variable and no substitution is followed, so neither may stand anywhere.
    !line.contains(['$', '`'])
        && !elsewhere(line)
        && lex::lex(line).is_some_and(|commands| commands.iter().all(|command| reads(command, shimmed)))
}

fn reads(command: &Command, shimmed: bool) -> bool {
    let Some((name, args)) = command.words.split_first() else { return false };
    if name.glob || command.words.iter().any(|word| elsewhere(&word.text) || word.text.contains("--run")) {
        return false;
    }
    let grep = matches!(name.text.as_str(), "grep" | "rg");
    let globbed: Vec<bool> = args.iter().map(|word| word.glob && !(grep && word.is_extension_option())).collect();
    let args: Vec<String> = args.iter().map(|word| word.text.clone()).collect();
    match name.text.as_str() {
        "cargo" => shimmed && !globbed.contains(&true) && cargo::plain_cargo(&args),
        "cd" => command.sequenced && !globbed.contains(&true) && enters(&args),
        "q" => !globbed.contains(&true) && q::reads(&args),
        other => forms::reads(other, &args, &globbed),
    }
}

/// `cd` to one folder as written.
fn enters(args: &[String]) -> bool {
    matches!(args, [folder] if !folder.is_empty() && !folder.starts_with('-') && !folder.contains('~'))
}

/// A path of another machine or a device, however its slashes are written.
fn elsewhere(text: &str) -> bool {
    let path = text.replace('\\', "/");
    path.contains("//") || path.contains("/??/")
}

#[cfg(test)]
mod tests;
