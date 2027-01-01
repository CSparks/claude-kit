//! The commands a shell line runs, one per segment: the words from the command word on, and the folder each runs in.

use std::collections::HashMap;

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, group_words, WalkOptions};
use kit_shell::folder_moves::{folders_per_segment, is_move, Folder};
use kit_shell::shell_lexer::{lex, LexOptions, Token, TokenKind};
use kit_shell::shell_segments::{readings, shell_of_tool, Segment};

const CHAIN: &str = "&&";

#[derive(Clone, Debug)]
pub struct Command {
    /// The lower-case command name, directory and `.exe` removed.
    pub name: String,
    pub args: Vec<Token>,
    /// The folder it runs in; `None` after a `cd` whose target cannot be read.
    pub dir: Option<String>,
    pub powershell: bool,
}

/// True for a word the shell would expand, so its text is not the path or name it stands for.
pub fn expands(word: &str) -> bool {
    word.contains(['$', '`'])
        || word.trim_start_matches(['"', '\'']).starts_with('~')
        || word.split('%').count() > 2
}

/// A path argument as an absolute native path, `None` when it cannot be known.
pub fn path_in(dir: Option<&str>, path: &str, env: &Env) -> Option<String> {
    let style = Style::native();
    let path = msys_to_native(path, env.is_windows(), &env.temp_dir());
    if is_absolute(style, &path) {
        return Some(resolve(style, &path, &[]));
    }
    dir.map(|dir| resolve(style, dir, &[&path]))
}

/// The segments of `command` as commands, one for each folder the shell may be in. `enters` says whether a `cd` into a
/// folder succeeds.
pub fn commands(command: &str, tool: &str, cwd: &str, env: &Env, enters: &dyn Fn(&str) -> bool) -> Vec<Command> {
    let shell = shell_of_tool(tool);
    let mut found = Vec::new();
    // How often each segment stands in a reading judged before. Its folders were known best there.
    let mut judged: HashMap<String, usize> = HashMap::new();
    for reading in readings(command, shell).all {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for part in &reading.parts {
            *counts.entry(part.text.trim().to_string()).or_default() += 1;
        }
        let folders = folders_per_segment(command, &reading.parts, cwd, shell, env, enters);
        let is_new = |part: &Segment| counts.get(part.text.trim()) > judged.get(part.text.trim());
        found.extend(commands_of(&reading.parts, folders, shell, &is_new));
        for (text, count) in counts {
            let known = judged.entry(text).or_default();
            *known = count.max(*known);
        }
    }
    found
}

/// The commands `is_wanted` takes of one reading, `folders` naming where each of its segments runs.
fn commands_of(parts: &[Segment], folders: Vec<Vec<Folder>>, shell: &str, is_wanted: &dyn Fn(&Segment) -> bool) -> Vec<Command> {
    let powershell = shell == "powershell";
    let mut found = Vec::new();
    // The folders the last move of this `&&` chain left: what follows it runs only where the move succeeded.
    let mut left: Vec<Folder> = Vec::new();
    for (part, folders) in parts.iter().zip(folders) {
        if part.after != CHAIN {
            left.clear();
        }
        let moved: Vec<Folder> = folders.iter().filter(|dir| !left.contains(dir)).cloned().collect();
        let folders = if moved.is_empty() { folders } else { moved };
        let mut tokens = lex(&part.text, LexOptions::shell(shell)).tokens;
        tokens.retain(|t| !t.redirect && t.kind == TokenKind::Word);
        let grouped = group_words(&tokens.iter().map(|t| &t.value).collect::<Vec<_>>());
        tokens.drain(..grouped);
        let values: Vec<&str> = tokens.iter().map(|t| t.value.as_str()).collect();
        let options = WalkOptions { extra_wrapper: None, operands: &[], strict: false };
        let Some(at) = command_word_index(&values, &options) else { continue };
        let name = command_name(values[at]).to_ascii_lowercase();
        let args = tokens.split_off(at + 1);
        if is_move(&name) {
            left = folders;
            continue;
        }
        if !is_wanted(part) {
            continue;
        }
        // One folder that cannot be read leaves the whole command unread.
        let folders = if folders.contains(&None) { vec![None] } else { folders };
        found.extend(folders.into_iter().map(|dir| Command { name: name.clone(), args: args.clone(), dir, powershell }));
    }
    found
}
