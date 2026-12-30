//! What a clean-room agent's shell line may not do: run a search without the switch, run one that cannot take it, or
//! name a closed file.

use hook_core::Call;
use kit_base::jspath::slashed;
use kit_base::percent::unescaped;
use kit_shell::command_leads::command_leads;
use kit_shell::shell_segments::{segments, shell_args, shell_of_tool};

/// The verbs that answer from files and take the switch.
const SWITCHED: &[&str] = &["code", "sym", "file", "lines"];
/// The verbs whose answers quote files and take no switch.
const UNSWITCHABLE: &[&str] = &["fts", "similar"];
const SWITCH: &str = "--clean-room";
const SHELLS: &[&str] = &["bash", "sh", "powershell", "pwsh", "cmd"];
const INLINE: &[&str] = &["-c", "-command", "/c", "-lc"];
/// What an address of another machine starts with.
const REMOTE: &[&str] = &["http://", "https://", "ssh://", "git://"];
/// A query, a fragment, curl's own patterns and a shell variable.
const UNTOLD_IN_ADDRESS: [char; 7] = ['?', '#', '[', ']', '{', '}', '$'];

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

/// `word` without `lead`, in any case.
fn without<'a>(word: &'a str, lead: &str) -> Option<&'a str> {
    word.get(..lead.len()).filter(|start| start.eq_ignore_ascii_case(lead)).map(|_| &word[lead.len()..])
}

/// The path of a `file:` address, `rest` being what follows the scheme. None where it names another machine, or may stand
/// for another path than the one written.
fn file_of_address(rest: &str) -> Option<String> {
    let rest = slashed(rest);
    if rest.contains(UNTOLD_IN_ADDRESS) {
        return None;
    }
    let path = match rest.strip_prefix("//") {
        Some(named) => {
            let (host, path) = named.split_at(named.find('/')?);
            (host.is_empty() || host.eq_ignore_ascii_case("localhost")).then_some(path)?
        }
        None => &rest,
    };
    let path = unescaped(path)?;
    let from_drive = path.strip_prefix('/').filter(|below| matches!(below.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic()));
    Some(from_drive.unwrap_or(&path).to_string())
}

/// Whether a word is, or names, a closed file. Only an address of another machine is no path, and with a `..` in it that
/// and a `rev:path` may name a file here as well (`http://../a.h` opens `a.h`).
fn names_closed(word: &str, holds: &dyn Fn(&str) -> bool) -> bool {
    let climbs = word.split(['/', '\\']).any(|part| part == "..");
    if !climbs && REMOTE.iter().any(|scheme| without(word, scheme).is_some()) {
        return false;
    }
    if let Some(rest) = without(word, "file:").filter(|rest| rest.starts_with(['/', '\\', '%'])) {
        return file_of_address(rest).is_none_or(|path| holds(&path));
    }
    // A colon after a drive letter is part of the path.
    let Some((rev, path)) = word.split_once(':').filter(|(before, _)| before.len() > 1) else { return holds(word) };
    let is_rev_path = cfg!(windows) && !climbs && !path.contains(':');
    holds(path) || if is_rev_path { holds(rev) } else { holds(word) }
}

/// The first word of the line that names a closed file, a `rev:path` read included.
fn closed_word<'a>(command: &'a str, holds: &dyn Fn(&str) -> bool) -> Option<&'a str> {
    let mut words = command.split(|c: char| c.is_whitespace() || "'\"`;|&()<>=".contains(c));
    words.find(|word| !word.is_empty() && !word.starts_with('-') && names_closed(word, holds))
}

pub fn breach(call: &Call, command: &str, holds: &dyn Fn(&str) -> bool) -> Option<String> {
    searches(command, shell_of_tool(call.payload.tool_name()))
        .or_else(|| closed_word(command, holds).map(|word| format!("the command names {word}, which closed_paths lists")))
}
