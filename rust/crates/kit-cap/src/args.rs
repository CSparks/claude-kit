//! The options of a `cap` command line. They may stand anywhere among the words.

use std::sync::LazyLock;

use kit_base::jstext::trim;
use kit_store::command::{Call, Stop};
use regex::{Captures, Regex};

use crate::refuse;

const APART: &str = "--not-dup";
const FILE: &str = "--file";
const PROJECT: [&str; 2] = ["--project", "-p"];
const DONE: &str = "--done";

/// `--not-dup <ids>` typed inside the quoted text.
static APART_IN_TEXT: LazyLock<Regex> = LazyLock::new(|| kit_store::js::regex(r"\s--not-dup(?:=|\s+)(\S+)"));

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Typed {
    /// The item is dealt with: it is recorded, not queued.
    pub is_done: bool,
    pub project: Option<String>,
    /// The ids checked and judged different work.
    pub apart: Vec<String>,
    /// The words that are no option, the text of `--file` last.
    pub words: Vec<String>,
    pub has_file: bool,
}

/// The value of `--name=value` on one line.
fn joined<'a>(arg: &'a str, name: &str) -> Option<&'a str> {
    let value = arg.strip_prefix(name)?.strip_prefix('=')?;
    Some(value).filter(|value| !value.is_empty() && !value.contains(['\n', '\r']))
}

fn ids(list: &str) -> impl Iterator<Item = String> + '_ {
    list.split(',').map(trim).filter(|id| !id.is_empty()).map(str::to_string)
}

/// Takes `--name value` and `--name=value` out of the words; the last value given holds, "" for an option that ended the line.
fn take(words: &mut Vec<String>, names: &[&str]) -> Option<String> {
    let mut found = None;
    let mut left = std::mem::take(words).into_iter();
    while let Some(word) = left.next() {
        if let Some(value) = joined(&word, names[0]) {
            found = Some(value.to_string());
        } else if names.contains(&word.as_str()) {
            found = Some(left.next().unwrap_or_default());
        } else {
            words.push(word);
        }
    }
    found
}

fn file_text(call: &Call, path: &str) -> Result<String, Stop> {
    let text = if path.is_empty() { Err("ENOENT".to_string()) } else { call.text(path) };
    let text = text.map_err(|why| refuse(format!("--file \"{path}\" cannot be read ({})", why.split(':').next().unwrap_or_default())))?;
    let text = trim(&text);
    if text.is_empty() { Err(refuse(format!("--file \"{path}\" holds no text"))) } else { Ok(text.to_string()) }
}

pub fn parse(call: &Call) -> Result<Typed, Stop> {
    let mut typed = Typed::default();
    let mut given = call.args.iter();
    while let Some(arg) = given.next() {
        if let Some(list) = joined(arg, APART) {
            typed.apart.extend(ids(list));
        } else if arg == APART {
            typed.apart.extend(ids(given.next().map_or("", String::as_str)));
        } else {
            let word = APART_IN_TEXT.replace_all(arg, |found: &Captures| {
                typed.apart.extend(ids(&found[1]));
                ""
            });
            typed.words.push(word.into_owned());
        }
    }
    typed.is_done = typed.words.iter().any(|word| word == DONE);
    typed.words.retain(|word| word != DONE);
    typed.project = take(&mut typed.words, &PROJECT).filter(|name| !name.is_empty());
    if let Some(path) = take(&mut typed.words, &[FILE]) {
        typed.words.push(file_text(call, &path)?);
        typed.has_file = true;
    }
    if typed.words.is_empty() { Err(refuse("nothing to capture")) } else { Ok(typed) }
}
