//! What a clean-room agent's shell line may not do: run a search without the switch, run one that cannot take it, or
//! name a closed file.

use hook_core::Call;
use kit_shell::command_leads::command_leads;
use kit_shell::shell_segments::{segments, shell_args, shell_of_tool};

/// The verbs that answer from files and take the switch.
const SWITCHED: &[&str] = &["code", "sym", "file", "lines"];
/// The verbs whose answers quote files and take no switch.
const UNSWITCHABLE: &[&str] = &["fts", "similar"];
const SWITCH: &str = "--clean-room";
const SHELLS: &[&str] = &["bash", "sh", "powershell", "pwsh", "cmd"];
const INLINE: &[&str] = &["-c", "-command", "/c", "-lc"];
const PREFIXES: &[&str] = &["do", "then", "else", "elif", "if", "while", "until", "!", "time", "command", "exec", "nohup", "env"];

/// Lower-case basename of a command word, without the extension a launcher adds.
fn tool(word: &str) -> String {
    let word = word.trim_start_matches(['(', '{', '`', '$']);
    let base = word.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    [".cmd", ".exe", ".ps1", ".mjs"].iter().find_map(|end| base.strip_suffix(end)).unwrap_or(&base).to_string()
}

/// The breach of one command, given its word and arguments.
fn of_command(name: &str, args: &[String]) -> Option<String> {
    let (name, args) = match name {
        "node" => {
            let at = args.iter().position(|a| !a.starts_with('-'))?;
            (tool(&args[at]), &args[at + 1..])
        }
        _ => (name.to_string(), args),
    };
    if name == "code-graph" {
        return Some("code-graph prints what closed files define".to_string());
    }
    if name != "q" {
        return None;
    }
    let at = (0..args.len()).find(|&i| !args[i].starts_with('-') && (i == 0 || args[i - 1] != "--root"))?;
    let verb = args[at].trim_end_matches([')', '`']);
    if UNSWITCHABLE.contains(&verb) {
        return Some(format!("`q {verb}` quotes files and takes no {SWITCH}"));
    }
    // After a lone `--` every word is search text.
    let switched = args.iter().take_while(|a| *a != "--").any(|a| a.trim_end_matches([')', '`']) == SWITCH);
    (SWITCHED.contains(&verb) && !switched).then(|| format!("`q {verb}` without {SWITCH}"))
}

/// Every command the line runs: the quote-aware segments, and inside a substitution or an unreadable line every lead.
fn searches(command: &str, shell: &str) -> Option<String> {
    let parts = segments(command, shell);
    let blind = |text: &str| command_leads(text).iter().find_map(|lead| of_command(&tool(&lead.tool), &lead.args));
    if parts.ambiguous() {
        return blind(command);
    }
    parts.parts.iter().find_map(|segment| {
        let words = shell_args(&segment.text);
        let at = words.iter().position(|w| !PREFIXES.contains(&w.as_str()) && !(w.contains('=') && !w.starts_with('-')))?;
        let (name, args) = (tool(&words[at]), &words[at + 1..]);
        if SHELLS.contains(&name.as_str()) {
            let inline = args.iter().position(|a| INLINE.contains(&a.to_lowercase().as_str()));
            if let Some(found) = inline.and_then(|i| searches(&args[i + 1..].join(" "), shell)) {
                return Some(found);
            }
        }
        let mut inside = segment.text.split("$(").skip(1).chain(segment.text.split('`').skip(1));
        of_command(&name, args).or_else(|| inside.find_map(blind))
    })
}

/// The first word of the line that names a closed file, a `rev:path` read included.
fn closed_word<'a>(command: &'a str, holds: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    let words = command.split(|c: char| c.is_whitespace() || "'\"`;|&()<>=".contains(c));
    words.filter(|w| !w.is_empty() && !w.starts_with('-')).find(|word| {
        // A colon after a drive letter is part of the path.
        let after_rev = word.split_once(':').filter(|(before, _)| before.len() > 1).map(|(_, path)| path);
        holds(word) || after_rev.is_some_and(holds)
    })
}

pub fn breach(call: &Call, command: &str, holds: &dyn Fn(&str) -> bool) -> Option<String> {
    searches(command, shell_of_tool(call.payload.tool_name()))
        .or_else(|| closed_word(command, holds).map(|word| format!("the command names {word}, which closed_paths lists")))
}
