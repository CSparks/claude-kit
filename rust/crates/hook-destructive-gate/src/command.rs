//! The commands a shell line runs, one per segment: the words from the command word on, and the folder each runs in.

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;
use kit_shell::command_lead::{command_name, command_word_index, WalkOptions};
use kit_shell::shell_lexer::{lex, LexOptions, Token, TokenKind};
use kit_shell::shell_segments::{segments, shell_of_tool};

const MOVES: &[&str] = &["cd", "chdir", "pushd", "set-location", "sl"];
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

type Dirs = Vec<Option<String>>;

fn add(dirs: &mut Dirs, more: Dirs) {
    for dir in more {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
}

/// Where the shell may be as a line runs.
#[derive(Clone)]
struct Place {
    here: Dirs,
    /// Where it is when the `&&` chain so far stopped at a `cd` that failed.
    stopped: Dirs,
}

impl Place {
    /// Moves to `target`; where `enters` says there is no such folder, the shell also stays for what follows the chain.
    fn enter(&mut self, target: Option<&Token>, env: &Env, enters: &dyn Fn(&str) -> bool) {
        for from in std::mem::take(&mut self.here) {
            let to = target.filter(|t| !expands(&t.raw)).and_then(|t| path_in(from.as_deref(), &t.literal, env));
            if to.as_deref().is_some_and(|to| !enters(to)) {
                add(&mut self.stopped, vec![from]);
            }
            add(&mut self.here, vec![to]);
        }
    }
}

/// The segments of `command` as commands, one for each folder the shell may be in. A line whose quoting cannot be
/// resolved gives none. `enters` says whether a `cd` into a folder succeeds.
pub fn commands(command: &str, tool: &str, cwd: &str, env: &Env, enters: &dyn Fn(&str) -> bool) -> Vec<Command> {
    let shell = shell_of_tool(tool);
    let powershell = shell == "powershell";
    let split = segments(command, shell);
    if split.ambiguous() {
        return Vec::new();
    }
    let mut place = Place { here: vec![Some(cwd.to_string())], stopped: Vec::new() };
    // Where each open group began, and each `pushd`. A PowerShell group is no subshell.
    let (mut groups, mut pushed): (Vec<Place>, Vec<Dirs>) = (Vec::new(), Vec::new());
    let mut found = Vec::new();
    for part in &split.parts {
        if part.after != CHAIN {
            let stopped = std::mem::take(&mut place.stopped);
            add(&mut place.here, stopped);
        }
        let mut tokens = lex(&part.text, LexOptions::shell(shell)).tokens;
        tokens.retain(|t| !t.redirect);
        let brackets: Vec<(usize, TokenKind)> = tokens
            .iter()
            .filter(|t| !powershell && t.op != "`" && matches!(t.kind, TokenKind::Open | TokenKind::Close))
            .map(|t| (t.start, t.kind))
            .collect();
        tokens.retain(|t| t.kind == TokenKind::Word);
        let grouped = tokens.iter().take_while(|t| matches!(t.value.as_str(), "{" | "}" | "!" | "&")).count();
        tokens.drain(..grouped);
        let values: Vec<&str> = tokens.iter().map(|t| t.value.as_str()).collect();
        let options = WalkOptions { extra_wrapper: None, operands: &[], strict: false };
        let at = command_word_index(&values, &options);
        let starts = at.map_or(usize::MAX, |at| tokens[at].start);
        let (before, behind): (Vec<_>, Vec<_>) = brackets.into_iter().partition(|(at, _)| *at < starts);
        let mut cross = |place: &mut Place, brackets: Vec<(usize, TokenKind)>| {
            for (_, kind) in brackets {
                if kind == TokenKind::Open {
                    groups.push(place.clone());
                } else if let Some(began) = groups.pop() {
                    *place = began;
                }
            }
        };
        cross(&mut place, before);
        if let Some(at) = at {
            let name = command_name(values[at]).to_ascii_lowercase();
            let args = tokens.split_off(at + 1);
            if MOVES.contains(&name.as_str()) {
                if name == "pushd" {
                    pushed.push(place.here.clone());
                }
                let target = args.iter().rfind(|a| !a.value.starts_with('-') && !a.value.eq_ignore_ascii_case("/d"));
                place.enter(target, env, enters);
            } else if name == "popd" {
                place.here = pushed.pop().unwrap_or(place.here);
            } else {
                found.extend(place.here.iter().map(|dir| Command { name: name.clone(), args: args.clone(), dir: dir.clone(), powershell }));
            }
        }
        cross(&mut place, behind);
    }
    found
}
