//! A shell segment that runs the kit's move-lines verb, judged by the files it names. The kit verb is the bare command
//! `move-lines` (or `move-lines.mjs`), or `node <script>` where the script is a move-lines.mjs sitting beside
//! move-lines/plan.mjs; anything else of that name is a scratch copy and never the verb.

use std::path::Path;

use kit_base::jspath::{basename, dirname, join, realpath, resolve, Style};

use super::guard::move_lines_problem;
use super::kit_led::KitCall;
use super::node_args::node_script_name;
use crate::move_lines_args::parse_move_lines_args;
use crate::shell_segments::{shell_args, to_path};

const SCRIPT: &str = "move-lines.mjs";
const NOT_THE_VERB: &str = "this is not the kit verb: run the bare command move-lines";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveCall {
    /// Empty when the call is the kit verb and its arguments pass the guard; the gates treat it as a kit verb only then.
    pub problem: String,
    /// The source and every destination the call names, absolute; empty when the arguments could not be read.
    pub paths: Vec<String>,
}

enum Read<'a> {
    Verb(&'a [String]),
    Impostor,
}

fn name_of(word: &str) -> &str {
    let name = basename(Style::native(), word);
    let cut = name.len().checked_sub(4).filter(|&at| {
        [".exe", ".cmd", ".bat"].iter().any(|ext| name.as_bytes()[at..].eq_ignore_ascii_case(ext.as_bytes()))
    });
    cut.map_or(name, |at| &name[..at])
}

fn is_kit_script(path: &str, call: &KitCall) -> bool {
    let style = Style::native();
    let Some(real) = realpath(&resolve(style, call.cwd, &[&to_path(path, call.env)])) else { return false };
    let sibling = join(style, &[&dirname(style, &real), "move-lines", "plan.mjs"]);
    basename(style, &real) == SCRIPT && Path::new(&sibling).exists()
}

/// The kit verb's arguments, something named like it, or `None` for any other command.
fn read_call<'a>(words: &'a [String], call: &KitCall) -> Option<Read<'a>> {
    let name = name_of(&words[0]);
    if name.eq_ignore_ascii_case("move-lines") || name.eq_ignore_ascii_case(SCRIPT) {
        let pathed = words[0].contains(['\\', '/']);
        return Some(if pathed { Read::Impostor } else { Read::Verb(&words[1..]) });
    }
    if !name.eq_ignore_ascii_case("node") || node_script_name(&words[1..]).to_lowercase() != SCRIPT {
        return None;
    }
    let at = words.iter().enumerate().skip(1).find(|(_, w)| name_of(w).to_lowercase() == SCRIPT);
    Some(match at {
        Some((at, word)) if is_kit_script(word, call) => Read::Verb(&words[at + 1..]),
        _ => Read::Impostor,
    })
}

fn is_env_assignment(word: &str) -> bool {
    let name = word.split_once('=').map_or("", |(name, _)| name);
    name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `None` when no segment word is named move-lines: the segment is no call.
pub fn move_lines_call(text: &str, call: &KitCall) -> Option<MoveCall> {
    let all = shell_args(text);
    let skip = all.iter().take_while(|w| is_env_assignment(w)).count();
    let words = &all[skip..];
    if words.is_empty() {
        return None;
    }
    let args = match read_call(words, call)? {
        Read::Impostor => return Some(MoveCall { problem: NOT_THE_VERB.to_string(), paths: Vec::new() }),
        Read::Verb(args) => args,
    };
    Some(match parse_move_lines_args(args, call.cwd, call.env) {
        Ok(parsed) => {
            let dests: Vec<String> = parsed.specs.into_iter().map(|s| s.dest).collect();
            let problem = move_lines_problem(&parsed.source, &dests, call);
            let mut paths = vec![parsed.source];
            paths.extend(dests);
            MoveCall { problem, paths }
        }
        Err(message) => MoveCall { problem: message, paths: Vec::new() },
    })
}
