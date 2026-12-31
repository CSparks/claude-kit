//! What a clean-room agent's shell line may not do: run a search without the switch, run one that cannot take it, name a
//! closed file, or name what may be an address of a file.

use std::collections::HashSet;

use hook_core::Call;
use kit_shell::command_leads::command_leads;
use kit_shell::shell_segments::{segments, shell_args, shell_of_tool};

use crate::addresses::{fetches, is_remote, may_be_a_file, REMOTE};
use crate::readings::Readings;

/// The verbs that answer from files and take the switch.
const SWITCHED: &[&str] = &["code", "sym", "file", "lines", "value"];
/// The verbs whose answers quote files and take no switch; the records of a transcript hold what its tools read.
const UNSWITCHABLE: &[&str] = &["fts", "similar", "records"];
const SWITCH: &str = "--clean-room";
const SHELLS: &[&str] = &["bash", "sh", "powershell", "pwsh", "cmd"];
const INLINE: &[&str] = &["-c", "-command", "/c", "-lc"];
/// How many lines inside lines are read; a line that goes deeper is refused.
const DEEPEST: usize = 8;

/// What parts a line beside white space, and which of it may stand inside one word.
const BREAKS: &str = "'\"`;|&()<>=";
const INSIDE_A_WORD: &str = "'\"`=";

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

fn blind(text: &str) -> Option<String> {
    command_leads(text).iter().find_map(|lead| of_command(&tool(&lead.tool), &lead.args))
}

/// Every command the line runs. A `q` word starts one wherever it stands, so a runner before it (`timeout 30 q …`)
/// hides nothing; so does a quoted argument that is itself such a command, a shell's inline line and a substitution.
/// `depth`: how many more lines inside this one are read.
fn searches(command: &str, shell: &str, depth: usize) -> Option<String> {
    if depth == 0 {
        return Some(format!("the command holds more than {DEEPEST} command lines inside one another"));
    }
    let parts = segments(command, shell);
    if parts.ambiguous() {
        return blind(command);
    }
    parts.parts.iter().find_map(|segment| {
        let mut inside = segment.text.split("$(").skip(1).chain(segment.text.split('`').skip(1));
        among(&shell_args(&segment.text), shell, depth).or_else(|| inside.find_map(blind))
    })
}

/// The commands among the words of one segment.
fn among(words: &[String], shell: &str, depth: usize) -> Option<String> {
    let mut is_joined = false;
    for (at, word) in words.iter().enumerate() {
        let args = &words[at + 1..];
        let found = if word.contains(char::is_whitespace) {
            let mut lines = std::iter::once(0).chain(word.match_indices('\n').map(|(end, _)| end + 1)).map(|start| &word[start..]);
            // The text from the first such line on holds the later ones.
            let first = lines.find(|rest| rest.split_whitespace().next().is_some_and(is_search));
            first.and_then(|rest| searches(rest, shell, depth - 1))
        } else if SHELLS.contains(&tool(word).as_str()) {
            let line = args.iter().position(|a| INLINE.contains(&a.to_lowercase().as_str())).map_or(&[] as &[String], |inline| &args[inline + 1..]);
            // cmd and PowerShell run every word that follows. The first such text holds those of the shells after it.
            let joined = if line.len() > 1 && !is_joined { searches(&line.join(" "), shell, depth - 1) } else { None };
            is_joined |= line.len() > 1;
            joined.or_else(|| line.first().and_then(|own| searches(own, shell, depth - 1)))
        } else {
            of_command(&tool(word), args)
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Whether a word is, or names, a closed file. Only an address of another machine is no path, and with a `..` in it that
/// and a `rev:path` may name a file here as well (`http://../a.h` opens `a.h`).
fn names_closed(word: &str, holds: &dyn Fn(&str) -> bool) -> bool {
    let climbs = word.split(['/', '\\']).any(|part| part == "..");
    if !climbs && is_remote(word) {
        return false;
    }
    // A colon after a drive letter is part of the path.
    let Some((rev, path)) = word.split_once(':').filter(|(before, _)| before.len() > 1) else { return holds(word) };
    let is_rev_path = cfg!(windows) && !climbs && !path.contains(':');
    holds(path) || if is_rev_path { holds(rev) } else { holds(word) }
}

/// The words of a line without its options, broken at quotes and `=` too. A piece that begins with `-` inside a word is none.
fn words_of(line: &str) -> impl Iterator<Item = &str> {
    let mut before = ' ';
    line.split_inclusive(|c: char| c.is_whitespace() || BREAKS.contains(c)).filter_map(move |piece| {
        let word = piece.trim_end_matches(|c: char| c.is_whitespace() || BREAKS.contains(c));
        let is_option = word.starts_with('-') && !INSIDE_A_WORD.contains(before);
        before = piece.chars().next_back().unwrap_or(' ');
        (!word.is_empty() && !is_option).then_some(word)
    })
}

/// What a word of the line, in any of its readings, names and may not: a closed file, a `rev:path` read included, and what
/// may be an address of a file.
fn closed_word(command: &str, shell: &str, has_list: bool, holds: &dyn Fn(&str) -> bool) -> Option<String> {
    let readings = match Readings::of(command, shell) {
        Ok(readings) => readings.texts,
        Err(why) => return Some(format!("the command {why}: write it plainly, or put the text into a file")),
    };
    let words = || readings.iter().flat_map(|text| words_of(text));
    let is_fetched = words().any(|word| fetches(word, &tool(word)));
    let mut seen = HashSet::new();
    let mut each_once = words().filter(|word| seen.insert(*word));
    each_once.find_map(|word| {
        if may_be_a_file(word, has_list || is_fetched, is_fetched) {
            return Some(format!("the command names {word}, which may be an address of a file: write a file as its plain path, and another machine's address from its first letter on ({})", REMOTE.join(", ")));
        }
        names_closed(word, holds).then(|| format!("the command names {word}, which closed_paths lists"))
    })
}

/// `has_list`: the project of the call says what is closed.
pub fn breach(call: &Call, command: &str, has_list: bool, holds: &dyn Fn(&str) -> bool) -> Option<String> {
    let shell = shell_of_tool(call.payload.tool_name());
    searches(command, shell, DEEPEST).or_else(|| closed_word(command, shell, has_list, holds))
}
