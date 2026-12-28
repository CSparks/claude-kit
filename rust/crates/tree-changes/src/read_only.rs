//! Whether a shell line is proven to read only, with a plain cargo build allowed beside the reads (KIT-D239). The proof
//! is a closed list: a line is proven when every part of it has a known form, and nothing else is. A line not proven is
//! judged as any command is, so this list never has to name a danger. It reads the text alone and asks the disk nothing.

mod cargo;
mod forms;
mod lex;

use std::collections::HashMap;

use hook_core::Call;
use lex::{Command, Join, Part, Word};

/// Variables a line may set and use, none of which a program reads.
const NAMES: &[&str] = &["D", "F", "L", "P", "S", "T", "dir", "file", "log", "out", "repo", "root"];

/// [`only_reads`] of the shell command of one call.
pub fn call_only_reads(call: &Call) -> bool {
    let powershell = call.payload.tool_name() == "PowerShell";
    only_reads(call.payload.command(), powershell, &call.kit_root, &call.env.home_dir())
}

/// `kit_root` and `home` say where the kit's own build prefix may point.
pub fn only_reads(line: &str, powershell: bool, kit_root: &str, home: &str) -> bool {
    lex::lex(line, powershell).is_some_and(|commands| Line { powershell, kit_root, home }.proven(&commands))
}

struct Line<'a> {
    powershell: bool,
    kit_root: &'a str,
    home: &'a str,
}

impl Line<'_> {
    fn proven(&self, commands: &[Command]) -> bool {
        let (mut values, mut shimmed, mut at) = (HashMap::new(), false, 0);
        while let Some(command) = commands.get(at) {
            at += 1;
            if !self.powershell && commands.get(at).is_some_and(|next| cargo::is_prefix(command, next, self.kit_root, self.home)) {
                (shimmed, at) = (true, at + 1);
                continue;
            }
            if !self.powershell && assigns(command, &mut values) {
                continue;
            }
            let Some(words) = command.words.iter().map(|word| expanded(word, &values)).collect::<Option<Vec<_>>>() else { return false };
            if words.iter().any(|word| elsewhere(word)) || !self.reads(&command.words[0], &words, shimmed) {
                return false;
            }
        }
        true
    }

    fn reads(&self, first: &Word, words: &[String], shimmed: bool) -> bool {
        // A command named through a variable is not read.
        let (Some(name), Some((_, args))) = (first.literal(), words.split_first()) else { return false };
        if self.powershell {
            forms::powershell_reads(&name, args)
        } else if name == "cargo" {
            shimmed && cargo::plain_cargo(args)
        } else {
            forms::bash_reads(&name, args)
        }
    }
}

/// True for a command that only sets one listed variable, in the line's own sequence; the value is noted.
fn assigns(command: &Command, values: &mut HashMap<String, String>) -> bool {
    // After `&&` an assignment may not run.
    let in_sequence = matches!(command.before, None | Some(Join::Then)) && matches!(command.after, None | Some(Join::Then | Join::And));
    let [word] = command.words.as_slice() else { return false };
    let Some((Part::Text(head), rest)) = word.parts.split_first() else { return false };
    let Some((name, value)) = head.split_once('=').filter(|(name, _)| in_sequence && NAMES.contains(name)) else { return false };
    let mut value = value.to_string();
    for part in rest {
        match part {
            Part::Text(text) => value.push_str(text),
            Part::Var { name, .. } => match values.get(name) {
                Some(held) => value.push_str(held),
                None => return false,
            },
        }
    }
    values.insert(name.to_string(), value);
    true
}

/// The word the program gets. None for a variable the line did not set, or one the shell would split or glob.
fn expanded(word: &Word, values: &HashMap<String, String>) -> Option<String> {
    word.parts.iter().map(|part| match part {
        Part::Text(text) => Some(text.clone()),
        Part::Var { name, quoted } => {
            let whole = |value: &&String| *quoted || (!value.is_empty() && !value.contains([' ', '\t', '\n', '*', '?', '[']));
            values.get(name).filter(whole).cloned()
        }
    }).collect()
}

/// A path of another machine or a device, standing alone or attached to its option.
fn elsewhere(word: &str) -> bool {
    let attached = word.strip_prefix('-').filter(|rest| !rest.starts_with('-')).and_then(|rest| rest.char_indices().nth(1));
    let attached = attached.map(|(at, _)| &word[at + 1..]);
    let valued = word.split_once('=').map(|(_, value)| value);
    [Some(word), attached, valued].into_iter().flatten().any(another_machine)
}

fn another_machine(path: &str) -> bool {
    let path = path.replace('\\', "/");
    path.starts_with("/??/") || path.strip_prefix("//").is_some_and(|rest| rest.starts_with(|c: char| c != '/' && !c.is_whitespace()))
}

#[cfg(test)]
mod tests;
