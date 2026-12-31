//! The commits of a command line and what each takes (hooks/lib/commit-spec.mjs). A path written as a variable is read
//! from the assignments of the same command.

use std::sync::LazyLock;

use kit_base::jspath::{join, Style};
use kit_base::local_files;
use kit_base::Env;
use kit_shell::hits::git_calls::{commit_calls, GitCall};
use kit_shell::inert::shell_variables::{expand_variables, preceding_values};
use kit_shell::shell_segments::{dequoted, segments};
use regex::Regex;

use crate::named_folder::{acts_in, with_printed_folders_whole};
use crate::parse::VALUE_OPTIONS;

/// More paths than this from one word count as not known.
const MOST_PATHS: usize = 2000;
/// The letters whose value may follow them in the same word.
const VALUE_LETTERS: [char; 7] = ['m', 'F', 't', 'c', 'C', 'S', 'u'];
/// Of these, the ones that take the next word when nothing follows them.
const NEXT_WORD_LETTERS: [char; 5] = ['m', 'F', 't', 'c', 'C'];
const LINE_GOES_ON: &str = "\\";

static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)(?:^|[\s;&|({])([A-Za-z_]\w*)\+?=((?:"(?:[^"\\]|\\.)*"|'[^']*'|[^\s;&|()<>"'])*)"#)
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});
static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)^([^$]*)\$(?:([A-Za-z_]\w*)|\{([A-Za-z_]\w*)\})(.*)$").unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// What a `git commit` takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    Paths(Vec<String>),
    All,
    Staged,
    /// Only the shell knows the paths: everything changed.
    Untold,
    /// The words of the call were not read: the whole dirty tree.
    Unread,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub dir: String,
    pub spec: Spec,
    /// Paths taken beside the index (`--include`).
    pub included: Vec<String>,
    /// The words after `commit`, variables the command assigned before it replaced.
    pub words: Vec<String>,
}

/// Every value `text` may have with the variables `given` assigns, whichever assignment came last; `None` when one is not
/// written out. A name being read counts as empty in its own value: its other values are listed beside it.
fn values_of(text: &str, given: &[(String, String)], reading: &[&str]) -> Option<Vec<String>> {
    let Some(found) = VARIABLE.captures(text) else { return (!text.contains(['$', '`'])).then(|| vec![text.to_string()]) };
    let name = found.get(2).or_else(|| found.get(3)).map_or("", |m| m.as_str());
    let own = if reading.contains(&name) {
        vec![String::new()]
    } else {
        let deeper = [reading, &[name]].concat();
        let lists: Option<Vec<Vec<String>>> = given.iter().filter(|(n, _)| n == name).map(|(_, raw)| values_of(raw, given, &deeper)).collect();
        lists?.concat()
    };
    let rests = values_of(&found[4], given, reading)?;
    let before = &found[1];
    let known = !own.is_empty() && own.len() * rests.len() <= MOST_PATHS && !before.contains('`');
    known.then(|| own.iter().flat_map(|value| rests.iter().map(move |rest| format!("{before}{value}{rest}"))).collect())
}

/// `a/{b,c}.rs` as `a/b.rs` and `a/c.rs`, `None` for any other use of a brace.
fn unbraced(text: &str) -> Option<Vec<String>> {
    let Some((before, rest)) = text.split_once('{') else { return Some(vec![text.to_string()]) };
    let (choices, after) = rest.split_once('}').filter(|(choices, _)| choices.contains(',') && !choices.contains('{'))?;
    let each: Option<Vec<Vec<String>>> = choices.split(',').map(|choice| unbraced(&format!("{before}{choice}{after}"))).collect();
    each.map(|paths| paths.concat())
}

/// The paths a word of the commit names, `None` when only the shell knows them. A value with spaces is given whole and in
/// pieces: the quotes that would tell are gone.
fn paths_of(word: &str, dir: &str, given: &[(String, String)]) -> Option<Vec<String>> {
    let is_plain = |text: &str| !text.contains(['$', '`', '{']) && !text.starts_with(['~', '(', '@']);
    if is_plain(word) || local_files::exists(&join(Style::native(), &[dir, word])) {
        return Some(vec![word.to_string()]);
    }
    let values = values_of(word, given, &[])?;
    let pieces = values.iter().filter(|value| value.contains(char::is_whitespace)).flat_map(|value| value.split_whitespace());
    let paths: Option<Vec<Vec<String>>> = values.iter().map(String::as_str).chain(pieces).filter(|path| !path.is_empty()).map(unbraced).collect();
    paths.map(|paths| paths.concat()).filter(|paths| !paths.is_empty() && paths.iter().all(|path| is_plain(path)))
}

/// What the words after `commit` take, and the paths they include.
fn spec_of(words: &[String], paths_of: &dyn Fn(&str) -> Option<Vec<String>>) -> (Spec, Vec<String>) {
    let (mut named, mut all, mut include, mut untold) = (Vec::new(), false, false, false);
    let mut words = words.iter();
    let mut only_paths = false;
    while let Some(word) = words.next() {
        let word = word.as_str();
        if only_paths || !word.starts_with('-') {
            match paths_of(word) {
                Some(paths) => named.extend(paths),
                None => untold = true,
            }
        } else if word == "--" {
            only_paths = true;
        } else if word.starts_with("--") {
            all |= word == "--all";
            include |= word == "--include";
            untold |= word == "--pathspec-from-file" || word.starts_with("--pathspec-from-file=");
            if VALUE_OPTIONS.contains(&word) {
                words.next();
            }
        } else {
            let value_at = word.find(VALUE_LETTERS);
            let flags = &word[..value_at.unwrap_or(word.len())];
            all |= flags.contains('a');
            include |= flags.contains('i');
            if value_at == Some(word.len() - 1) && word.ends_with(NEXT_WORD_LETTERS) {
                words.next();
            }
        }
    }
    match (untold, named.is_empty(), include, all) {
        (true, ..) => (Spec::Untold, Vec::new()),
        (_, false, true, _) => (Spec::Staged, named),
        (_, false, ..) => (Spec::Paths(named), Vec::new()),
        (_, true, _, true) => (Spec::All, Vec::new()),
        (_, true, _, false) => (Spec::Staged, Vec::new()),
    }
}

/// The words of a call without their quotes, each command substitution one word as it is typed.
fn words_of(call: &GitCall) -> Vec<String> {
    let mut words = Vec::new();
    let mut pairs = call.args.iter().zip(&call.typed);
    while let Some((word, typed)) = pairs.next() {
        if typed == LINE_GOES_ON {
            continue;
        }
        let is_quoted = typed.starts_with(['"', '\'']);
        let is_substituted = !is_quoted && (typed.contains(['`', '{']) || typed.contains("$(") || typed.starts_with('('));
        let mut whole = if is_substituted { typed.clone() } else { word.clone() };
        if is_quoted && typed.ends_with(')') {
            whole.truncate(whole.trim_end_matches(')').len());
        }
        let is_open = |text: &str| text.matches('(').count() > text.matches(')').count() || text.matches('`').count() % 2 == 1;
        while is_substituted && is_open(&whole) {
            let Some((_, more)) = pairs.next() else { break };
            whole = format!("{whole} {more}");
        }
        words.push(whole);
    }
    words
}

/// The calls with the variables assigned before them replaced, or as typed when the line cannot be cut.
fn replaced(command: &str, shell: &str, env: &Env, calls: &[GitCall]) -> Vec<GitCall> {
    let read = segments(command, shell);
    let values = preceding_values(&read, shell);
    let replaced: Vec<GitCall> = if read.ambiguous() {
        Vec::new()
    } else {
        let texts = read.parts.iter().zip(&values).map(|(part, values)| expand_variables(&part.text, Some(values), shell));
        texts.flat_map(|text| commit_calls(&text, shell, "", env)).filter(|call| !call.unparsed).collect()
    };
    if replaced.len() == calls.len() { replaced } else { calls.to_vec() }
}

/// The different commits of a command started in `start`.
pub fn commits(command: &str, shell: &str, start: &str, env: &Env) -> Vec<Typed> {
    let command = &*with_printed_folders_whole(command);
    let calls = commit_calls(command, shell, start, env);
    let replaced = replaced(command, shell, env, &calls);
    let is_power = shell == "powershell";
    let given: Vec<(String, String)> = ASSIGNMENT
        .captures_iter(if is_power { "" } else { command })
        .map(|found| (found[1].to_string(), dequoted(&found[2])))
        .collect();
    let mut typed: Vec<Typed> = Vec::new();
    // Of the commits in a folder the line does not name, only one that comes first is judged, in the folder it left.
    let judged = calls.into_iter().zip(replaced).enumerate().filter(|(at, (call, _))| *at == 0 || !call.is_elsewhere);
    for (_, (call, replaced)) in judged {
        for dir in acts_in(&call.options, &call.stands_in, env) {
            let (spec, included) = if call.unparsed {
                (Spec::Unread, Vec::new())
            } else {
                spec_of(&words_of(if is_power { &replaced } else { &call }), &|word| paths_of(word, &dir, &given))
            };
            let commit = Typed { dir, spec, included, words: replaced.args.clone() };
            if !typed.contains(&commit) {
                typed.push(commit);
            }
        }
    }
    typed
}

#[cfg(test)]
mod tests;
