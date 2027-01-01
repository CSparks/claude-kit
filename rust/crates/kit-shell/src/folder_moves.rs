//! The folders each segment of a shell line may run in, for a guard that judges every one of them. It reads `cd`,
//! `chdir`, `pushd`, `popd`, `Set-Location`, `Push-Location`, `Pop-Location` and `sl`, past wrappers, and puts the
//! folder back where a Bash group or substitution closes.
//!
//! A move is sure only as a plain step of an `&&`, `;` or newline chain. Behind `||`, a pipe, `&`, a brace or a
//! compound word, or to a folder that cannot be entered, the shell may be on either side of it and both folders are
//! given. A target the shell would expand is `None`, beside the folder left. A caller judges each folder given.

use kit_base::jspath::{is_absolute, resolve, Style};
use kit_base::msys_path::msys_to_native;
use kit_base::Env;

use crate::command_lead::{command_name, command_word_index, group_words, WalkOptions};
use crate::shell_lexer::{lex, LexOptions, Token, TokenKind};
use crate::shell_segments::Segment;
use crate::temp_variables::expand_temp_variable;

/// A folder the shell may be in; `None` for one the line does not let anyone know.
pub type Folder = Option<String>;

const MOVES: [&str; 8] = ["cd", "chdir", "pushd", "popd", "set-location", "push-location", "pop-location", "sl"];
const PUSHES: [&str; 2] = ["pushd", "push-location"];
const POPS: [&str; 2] = ["popd", "pop-location"];
/// Words that make what follows them a step the shell may not take.
const STRUCTURE_WORDS: [&str; 18] = [
    "if", "then", "else", "elif", "fi", "for", "foreach", "while", "until", "do", "done", "case", "esac", "select",
    "switch", "function", "try", "trap",
];
const CHAIN: &str = "&&";
const SEQUENCE: [&str; 3] = ["start", CHAIN, ";"];

/// True when `path` is a folder now: the usual answer to whether a move into it succeeds.
pub fn enters_directory(path: &str) -> bool {
    kit_base::local_files::is_dir(path)
}

/// The folders of one segment to run git in: the known ones, and of those only the ones that are there when any is,
/// since git can run in no other.
pub fn git_folders(folders: Vec<Folder>) -> Vec<String> {
    let mut known: Vec<String> = folders.into_iter().flatten().collect();
    if known.iter().any(|folder| enters_directory(folder)) {
        known.retain(|folder| enters_directory(folder));
    }
    known
}

/// True for the name of a command that changes folder.
pub fn is_move(name: &str) -> bool {
    MOVES.iter().any(|word| name.eq_ignore_ascii_case(word))
}

/// True for a word the shell would expand, so its text is not the path it stands for.
fn expands(word: &str) -> bool {
    word.contains(['$', '`']) || word.trim_start_matches(['"', '\'']).starts_with('~') || word.split('%').count() > 2
}

fn add(folders: &mut Vec<Folder>, more: impl IntoIterator<Item = Folder>) {
    for folder in more {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
}

struct Reading {
    words: Vec<Token>,
    /// Group brackets before the command word, and behind it.
    before: Vec<TokenKind>,
    behind: Vec<TokenKind>,
    command: Option<usize>,
    compound: bool,
    /// A `!` stands before the command: a `&&` behind it goes on only where the command failed.
    negated: bool,
}

impl Reading {
    /// Whether the move `name` has more words than bash takes: it fails then, and the shell stays where it is.
    fn may_refuse(&self, name: &str) -> bool {
        let words = self.words.iter().skip(self.command.map_or(0, |at| at + 1));
        let most = usize::from(!POPS.contains(&name));
        words.filter(|a| !a.value.starts_with('-') && !a.value.eq_ignore_ascii_case("/d")).count() > most
    }

    /// The folder the move at `at` names.
    fn target_word(&self, at: usize) -> Option<&Token> {
        self.words[at + 1..].iter().rfind(|a| !a.value.starts_with('-') && !a.value.eq_ignore_ascii_case("/d"))
    }
}

/// A segment's words and groups. A PowerShell group is no subshell, so its brackets are not read.
fn reading(text: &str, shell: &str) -> Reading {
    let mut tokens = lex(text, LexOptions::shell(shell)).tokens;
    tokens.retain(|t| !t.redirect);
    let brackets: Vec<(usize, TokenKind)> = tokens
        .iter()
        .filter(|t| shell != "powershell" && t.op != "`" && matches!(t.kind, TokenKind::Open | TokenKind::Close))
        .map(|t| (t.start, t.kind))
        .collect();
    tokens.retain(|t| t.kind == TokenKind::Word);
    let compound = tokens.iter().any(|t| matches!(t.value.as_str(), "{" | "}"))
        || tokens.first().is_some_and(|t| STRUCTURE_WORDS.iter().any(|w| t.value.eq_ignore_ascii_case(w)));
    let grouped = group_words(&tokens.iter().map(|t| &t.value).collect::<Vec<_>>());
    let mut lead: Vec<Token> = tokens.drain(..grouped).collect();
    let values: Vec<&str> = tokens.iter().map(|t| t.value.as_str()).collect();
    let command = command_word_index(&values, &WalkOptions::default());
    lead.extend(tokens[..command.unwrap_or(0)].iter().cloned());
    let negated = lead.iter().any(|t| t.value == "!");
    let starts = command.map_or(usize::MAX, |at| tokens[at].start);
    let (before, behind): (Vec<_>, Vec<_>) = brackets.into_iter().partition(|(at, _)| *at < starts);
    let kinds = |list: Vec<(usize, TokenKind)>| list.into_iter().map(|(_, kind)| kind).collect();
    Reading { words: tokens, before: kinds(before), behind: kinds(behind), command, compound, negated }
}

#[derive(Clone)]
struct Place {
    here: Vec<Folder>,
    /// Where the shell is when the `&&` chain so far stopped short.
    stopped: Vec<Folder>,
}

struct Line<'a> {
    command: &'a str,
    shell: &'a str,
    env: &'a Env,
    enters: &'a dyn Fn(&str) -> bool,
}

impl Line<'_> {
    /// Where a move to `word` leads, and where else it may: bash drops a backslash the writer may have meant to stand.
    fn targets(&self, from: &Folder, word: Option<&Token>) -> (Folder, Option<Folder>) {
        let Some(word) = word else { return (None, None) };
        let other = (word.literal != word.value).then(|| self.target(from, &word.raw, &word.value));
        (self.target(from, &word.raw, &word.literal), other)
    }

    fn target(&self, from: &Folder, raw: &str, path: &str) -> Folder {
        let mut path = path.to_string();
        if expands(raw) {
            path = expand_temp_variable(&path, self.command, self.shell, self.env);
            if expands(&path) {
                return None;
            }
        }
        let style = Style::native();
        let path = msys_to_native(&path, self.env.is_windows(), &self.env.temp_dir());
        if is_absolute(style, &path) {
            return Some(resolve(style, &path, &[]));
        }
        from.as_ref().map(|from| resolve(style, from, &[&path]))
    }

    fn enter(&self, place: &mut Place, word: Option<&Token>, sure: bool, chained: bool) {
        for from in std::mem::take(&mut place.here) {
            let (to, other) = self.targets(&from, word);
            let enters = |to: &Folder| to.as_deref().is_some_and(|to| (self.enters)(to));
            // Bash goes only where the word without its backslashes names a folder.
            let entered = enters(other.as_ref().unwrap_or(&to));
            add(&mut place.here, [to]);
            add(&mut place.here, other.filter(enters));
            if !sure || !entered {
                add(&mut place.here, [from]);
            } else if chained {
                add(&mut place.stopped, [from]);
            }
        }
    }
}

/// Of the folders `from` a move of `command` may start in, those the shell is in no more once it succeeded. `text` is
/// the move's own segment. Empty where its success is not what the next step of an `&&` chain waits for, or where it
/// leads is not in its words.
pub fn folders_left(command: &str, text: &str, from: &[Folder], shell: &str, env: &Env) -> Vec<Folder> {
    let line = Line { command, shell, env, enters: &|_| true };
    let read = reading(text, shell);
    let Some(at) = read.command else { return Vec::new() };
    let pops = POPS.iter().any(|word| command_name(&read.words[at].value).eq_ignore_ascii_case(word));
    if pops || read.negated {
        return Vec::new();
    }
    let mut to = Vec::new();
    for folder in from {
        let (first, other) = line.targets(folder, read.target_word(at));
        add(&mut to, [Some(first), other].into_iter().flatten());
    }
    from.iter().filter(|folder| !to.contains(folder)).cloned().collect()
}

/// For each segment of `parts`, the segments of `command`, the folders its command may run in, the one the moves lead
/// to first. `enters` says whether a move into a folder succeeds; `shell` is the escape rule the words are read by.
pub fn folders_per_segment(
    command: &str,
    parts: &[Segment],
    start: &str,
    shell: &str,
    env: &Env,
    enters: &dyn Fn(&str) -> bool,
) -> Vec<Vec<Folder>> {
    let line = Line { command, shell, env, enters };
    let read: Vec<Reading> = parts.iter().map(|part| reading(&part.text, shell)).collect();
    let plain = !read.iter().any(|r| r.compound);
    let mut place = Place { here: vec![Some(start.to_string())], stopped: Vec::new() };
    // Where each open group began, and each pushed folder set.
    let (mut groups, mut pushed): (Vec<Place>, Vec<Vec<Folder>>) = (Vec::new(), Vec::new());
    let mut out = Vec::with_capacity(parts.len());
    for (i, (part, segment)) in parts.iter().zip(&read).enumerate() {
        if part.after != CHAIN {
            let stopped = std::mem::take(&mut place.stopped);
            add(&mut place.here, stopped);
        }
        let mut cross = |place: &mut Place, brackets: &[TokenKind]| {
            for kind in brackets {
                if *kind == TokenKind::Open {
                    groups.push(place.clone());
                } else if let Some(began) = groups.pop() {
                    *place = began;
                }
            }
        };
        cross(&mut place, &segment.before);
        out.push(place.here.clone());
        let name = segment.command.map(|at| command_name(&segment.words[at].value).to_ascii_lowercase()).unwrap_or_default();
        if MOVES.contains(&name.as_str()) {
            let sure = plain && !segment.negated && !segment.may_refuse(&name) && SEQUENCE.contains(&part.after) && parts.get(i + 1).is_none_or(|next| SEQUENCE.contains(&next.after));
            if POPS.contains(&name.as_str()) {
                let back = pushed.pop().unwrap_or_else(|| vec![None]);
                let left = std::mem::replace(&mut place.here, back);
                if !sure || place.here == [None] {
                    add(&mut place.here, left);
                }
            } else {
                if PUSHES.contains(&name.as_str()) {
                    pushed.push(place.here.clone());
                }
                let word = segment.command.and_then(|at| segment.target_word(at));
                line.enter(&mut place, word, sure, part.after == CHAIN);
            }
            if segment.negated {
                let here = place.here.clone();
                add(&mut place.stopped, here);
            }
        }
        cross(&mut place, &segment.behind);
    }
    out
}
