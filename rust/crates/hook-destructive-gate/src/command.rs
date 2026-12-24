//! The commands a shell line runs, one per segment: the words from the command word on, and the folder each runs in.

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, WalkOptions};
use kit_shell::shell_lexer::{words, LexOptions, Token};
use kit_shell::shell_segments::{segments, shell_of_tool};

const MOVES: &[&str] = &["cd", "chdir", "pushd", "set-location", "sl"];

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

/// The segments of `command` as commands. A line whose quoting cannot be resolved gives none.
pub fn commands(command: &str, tool: &str, cwd: &str, env: &Env) -> Vec<Command> {
    let shell = shell_of_tool(tool);
    let split = segments(command, shell);
    if split.ambiguous() {
        return Vec::new();
    }
    let mut dir = Some(cwd.to_string());
    let mut found = Vec::new();
    for part in &split.parts {
        let mut tokens = words(&part.text, LexOptions::shell(shell));
        tokens.retain(|t| !t.redirect);
        let grouped = tokens.iter().take_while(|t| matches!(t.value.as_str(), "{" | "}" | "!" | "&")).count();
        tokens.drain(..grouped);
        let values: Vec<&str> = tokens.iter().map(|t| t.value.as_str()).collect();
        let options = WalkOptions { extra_wrapper: None, operands: &[], strict: false };
        let Some(at) = command_word_index(&values, &options) else { continue };
        let name = command_name(values[at]).to_ascii_lowercase();
        let args = tokens.split_off(at + 1);
        if MOVES.contains(&name.as_str()) {
            let target = args.iter().rfind(|a| !a.value.starts_with('-') && !a.value.eq_ignore_ascii_case("/d"));
            dir = target.filter(|t| !expands(&t.raw)).and_then(|t| path_in(dir.as_deref(), &t.literal, env));
            continue;
        }
        found.push(Command { name, args, dir: dir.clone(), powershell: shell == "powershell" });
    }
    found
}
