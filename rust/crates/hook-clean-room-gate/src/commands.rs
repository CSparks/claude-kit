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

/// Lower-case basename of a command word, without the extension a launcher adds.
fn tool(word: &str) -> String {
    let word = word.trim_start_matches(['(', '{', '`', '$']);
    let base = word.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    [".cmd", ".exe", ".ps1", ".mjs"].iter().find_map(|end| base.strip_suffix(end)).unwrap_or(&base).to_string()
}

/// The breach of one command, given its word and arguments.
fn of_command(name: &str, args: &[String]) -> Option<String> {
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

fn is_search(word: &str) -> bool {
    matches!(tool(word).as_str(), "q" | "code-graph")
}

/// Every command the line runs. A `q` word starts one wherever it stands, so a runner before it (`timeout 30 q …`)
/// hides nothing; so does a quoted argument that is itself such a command, a shell's inline line and a substitution.
fn searches(command: &str, shell: &str) -> Option<String> {
    let parts = segments(command, shell);
    let blind = |text: &str| command_leads(text).iter().find_map(|lead| of_command(&tool(&lead.tool), &lead.args));
    if parts.ambiguous() {
        return blind(command);
    }
    parts.parts.iter().find_map(|segment| {
        let words = shell_args(&segment.text);
        let direct = words.iter().enumerate().find_map(|(at, word)| {
            let args = &words[at + 1..];
            if word.contains(char::is_whitespace) {
                let lines = std::iter::once(0).chain(word.match_indices('\n').map(|(end, _)| end + 1));
                let mut from_line = lines.map(|start| &word[start..]).filter(|rest| rest.split_whitespace().next().is_some_and(is_search));
                return from_line.find_map(|rest| searches(rest, shell));
            }
            if SHELLS.contains(&tool(word).as_str()) {
                let inline = args.iter().position(|a| INLINE.contains(&a.to_lowercase().as_str()));
                return inline.and_then(|i| searches(&args[i + 1..].join(" "), shell));
            }
            of_command(&tool(word), args)
        });
        let mut inside = segment.text.split("$(").skip(1).chain(segment.text.split('`').skip(1));
        direct.or_else(|| inside.find_map(blind))
    })
}

/// The first word of the line that names a closed file, a `rev:path` read included.
fn closed_word<'a>(command: &'a str, holds: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    let words = command.split(|c: char| c.is_whitespace() || "'\"`;|&()<>=".contains(c));
    words.filter(|w| !w.is_empty() && !w.starts_with('-') && !w.contains("://")).find(|word| {
        // A colon after a drive letter is part of the path.
        let after_rev = word.split_once(':').filter(|(before, _)| before.len() > 1).map(|(_, path)| path);
        holds(word) || after_rev.is_some_and(holds)
    })
}

pub fn breach(call: &Call, command: &str, holds: &dyn Fn(&str) -> bool) -> Option<String> {
    searches(command, shell_of_tool(call.payload.tool_name()))
        .or_else(|| closed_word(command, holds).map(|word| format!("the command names {word}, which closed_paths lists")))
}
