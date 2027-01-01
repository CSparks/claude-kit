//! The commands a shell line runs, one per segment: the words from the command word on, and the folder each runs in.

use std::collections::HashSet;

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, group_words, WalkOptions};
use kit_shell::folder_moves::{folders_left, folders_per_segment, is_move, Folder};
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
    let mut judged = Judged::new();
    let mut found = Vec::new();
    for reading in readings(command, shell).all {
        let folders = folders_per_segment(command, &reading.parts, cwd, shell, env, enters);
        found.extend(commands_of(command, &reading.parts, folders, shell, env, &mut judged));
    }
    found
}

/// The segments of the readings so far, each with a folder it runs in.
type Judged = HashSet<(String, Folder)>;

/// The commands of `parts`, one reading of `command`, that are not `judged`. `folders` names where each segment runs.
fn commands_of(
    command: &str,
    parts: &[Segment],
    folders: Vec<Vec<Folder>>,
    shell: &str,
    env: &Env,
    judged: &mut Judged,
) -> Vec<Command> {
    let powershell = shell == "powershell";
    let mut found = Vec::new();
    // The folders the last move of this `&&` chain left: what follows it runs only where the move succeeded.
    let mut left: Vec<Folder> = Vec::new();
    // What stood in `left` where each open group began: behind its bracket the chain goes on.
    let mut groups: Vec<Vec<Folder>> = Vec::new();
    for (part, folders) in parts.iter().zip(folders) {
        if part.after != CHAIN {
            left.clear();
        }
        let mut tokens = lex(&part.text, LexOptions::shell(shell)).tokens;
        let is_bracket = |t: &Token| !powershell && t.op != "`" && matches!(t.kind, TokenKind::Open | TokenKind::Close);
        let brackets: Vec<Token> = tokens.iter().filter(|t| is_bracket(t)).cloned().collect();
        tokens.retain(|t| !t.redirect && t.kind == TokenKind::Word);
        let grouped = group_words(&tokens.iter().map(|t| &t.value).collect::<Vec<_>>());
        tokens.drain(..grouped);
        let values: Vec<&str> = tokens.iter().map(|t| t.value.as_str()).collect();
        let options = WalkOptions { extra_wrapper: None, operands: &[], strict: false };
        let at = command_word_index(&values, &options);
        let starts = at.map_or(usize::MAX, |at| tokens[at].start);
        let (before, behind): (Vec<Token>, Vec<Token>) = brackets.into_iter().partition(|bracket| bracket.start < starts);
        cross(&mut left, &mut groups, &before);
        if let Some(at) = at {
            let moved: Vec<Folder> = folders.iter().filter(|dir| !left.contains(dir)).cloned().collect();
            let folders = if moved.is_empty() { folders } else { moved };
            let name = command_name(values[at]).to_ascii_lowercase();
            if is_move(&name) {
                left = folders_left(command, &part.text, &folders, shell, env);
            } else {
                let args = tokens.split_off(at + 1);
                // One folder that cannot be read leaves the whole command unread.
                let mut folders = if folders.contains(&None) { vec![None] } else { folders };
                folders.retain(|folder| judged.insert((part.text.trim().to_string(), folder.clone())));
                found.extend(folders.into_iter().map(|dir| Command { name: name.clone(), args: args.clone(), dir, powershell }));
            }
        }
        cross(&mut left, &mut groups, &behind);
    }
    found
}

/// Saves `left` at each bracket that opens a group, and puts it back where the group closes.
fn cross(left: &mut Vec<Folder>, groups: &mut Vec<Vec<Folder>>, brackets: &[Token]) {
    for bracket in brackets {
        if bracket.kind == TokenKind::Open {
            groups.push(left.clone());
        } else {
            *left = groups.pop().unwrap_or_default();
        }
    }
}
