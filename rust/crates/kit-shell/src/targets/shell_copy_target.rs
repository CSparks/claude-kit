//! What a cp, mv, Copy-Item or Move-Item call may write, read from the call's argument text under a STRICT allowlist.
//!
//! `proven` is set only for the shapes whose destination is known without running the shell: plain literal tokens, the
//! small set of options that cannot change where bytes land, and one source and one destination or several sources into
//! a directory. `landings[i]` is where `sources[i]` lands; `under` is where a source would land if the destination turns
//! out to be a directory. Everything else is uncertain: `writes` then lists every operand, every value glued to an
//! option, and `<operand>/any.rs`, so a gate judging them fails closed.

mod shapes;
mod tokens;

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use self::shapes::{
    parents_shape, plain_shape, recursive_shape, shape_of, strip_slash, with_glob_sources, ANY_SOURCE_NAME,
};
use super::powershell_parameter::{parameter_of, Parameter};
use super::{ascii_any_case, pattern};
use crate::js::{self, SPACE_CLASS};

pub use tokens::{expand_braces, tokenize, CopyToken};

const CP_SHORT: &str = "fpvnrR";
const MV_SHORT: &str = "fvn";
const CP_LONG: [&str; 5] = ["--force", "--preserve", "--verbose", "--no-clobber", "--recursive"];
const MV_LONG: [&str; 3] = ["--force", "--verbose", "--no-clobber"];
const PS_RECURSE: &str = "recurse";
const PS_SWITCHES: [&str; 2] = ["force", PS_RECURSE];
const PS_VALUE_PARAMS: [&str; 3] = ["path", "literalpath", "destination"];
const PARENTS_OPTION: &str = "--parents";
const TARGET_DIRECTORY: &str = "--target-directory";
const SUBSTITUTED_OPERAND: &str = "substituted-operand";
const LITERAL_NAME_PART: &str = "x";

static SHORT_CLUSTER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-([A-Za-z]+)$"));
static TARGET_OPTION: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:-t|--target-directory(?:=[^\n\r\u{2028}\u{2029}]*)?)$"));
static GNU_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^(?:{})$", ascii_any_case("cp|mv"))));
static PS_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^(?:{})$", ascii_any_case("copy-item|move-item"))));
static SUBSTITUTION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\([^()]*\)|`[^`]*`"));
static SUBSTITUTION_MARK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\(|`"));
static PLAIN_COMMAND: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r"^[A-Za-z0-9_{SPACE_CLASS}+%=:,-]*$")));

/// A copy whose destination is known without running the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub sources: Vec<String>,
    pub destination: String,
    pub landings: Vec<String>,
    pub under: Vec<String>,
    pub recursive: bool,
    pub directory: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyTargets {
    pub proven: Option<Shape>,
    pub writes: Vec<String>,
}

/// True for a token that begins with a hyphen or one of the dashes PowerShell takes for it.
pub fn is_option(token: &CopyToken) -> bool {
    token.v.starts_with(['-', '\u{2013}', '\u{2014}', '\u{2015}'])
}

fn parameter_token(token: &CopyToken) -> Option<Parameter> {
    let mut chars = token.v.chars();
    chars.next();
    parameter_of(&format!("-{}", chars.as_str()))
}

fn gnu_proven(tool: &str, tokens: &[CopyToken], globs: &HashSet<String>) -> Option<Shape> {
    let cp = tool.eq_ignore_ascii_case("cp");
    let (short, long): (&str, &[&str]) = if cp { (CP_SHORT, &CP_LONG) } else { (MV_SHORT, &MV_LONG) };
    let mut positional = Vec::new();
    let mut dir: Option<String> = None;
    let mut recursive = false;
    let mut parents = false;
    let mut rest = tokens.iter();
    while let Some(token) = rest.next() {
        if !is_option(token) {
            positional.push(token.v.clone());
            continue;
        }
        if token.quoted {
            return None;
        }
        let option = token.v.as_str();
        if option == PARENTS_OPTION && cp {
            parents = true;
            continue;
        }
        let joined = option.strip_prefix(TARGET_DIRECTORY).and_then(|r| r.strip_prefix('='));
        if option == "-t" || option == TARGET_DIRECTORY || joined.is_some() {
            let value = match joined {
                Some(value) => value,
                None => {
                    let next = rest.next()?;
                    if is_option(next) {
                        return None;
                    }
                    next.v.as_str()
                }
            };
            if value.is_empty() || dir.is_some() || globs.contains(value) {
                return None;
            }
            dir = Some(value.to_string());
        } else if let Some(cluster) = SHORT_CLUSTER.captures(option) {
            let letters = cluster.get(1).map_or("", |m| m.as_str());
            if !letters.chars().all(|c| short.contains(c)) {
                return None;
            }
            recursive |= letters.contains(['r', 'R']);
        } else if long.contains(&option) {
            recursive |= option == "--recursive";
        } else {
            return None;
        }
    }
    if parents {
        return parents_shape(&positional, dir.as_deref(), globs, recursive);
    }
    let shape = with_glob_sources(plain_shape(&positional, dir.as_deref())?, globs);
    Some(if recursive { recursive_shape(shape) } else { shape })
}

fn ps_proven(tokens: &[CopyToken]) -> Option<Shape> {
    let mut positional = Vec::new();
    let mut named: [Option<String>; 3] = [None, None, None];
    let mut recursive = false;
    let mut rest = tokens.iter();
    while let Some(token) = rest.next() {
        if !is_option(token) {
            positional.push(token.v.clone());
            continue;
        }
        if token.quoted {
            return None;
        }
        let Parameter { name, value: glued } = parameter_token(token)?;
        if PS_SWITCHES.contains(&name.as_str()) && glued.is_none() {
            recursive |= name == PS_RECURSE;
            continue;
        }
        let slot = PS_VALUE_PARAMS.iter().position(|p| *p == name)?;
        if named[slot].is_some() {
            return None;
        }
        let value = match glued {
            Some(value) => value,
            None => rest.next()?.v.clone(),
        };
        if value.is_empty() {
            return None;
        }
        named[slot] = Some(value);
    }
    let [path, literal, destination] = named;
    if path.is_some() && literal.is_some() {
        return None;
    }
    let mut positional = positional.into_iter();
    let source = path.or(literal).or_else(|| positional.next())?;
    let destination = destination.or_else(|| positional.next())?;
    if source.is_empty() || destination.is_empty() || positional.next().is_some() || destination.ends_with(['\\', '/']) {
        return None;
    }
    let shape = shape_of(&source, &destination);
    Some(if recursive { recursive_shape(shape) } else { shape })
}

// An option may carry a path: after `=`, or glued on (`-tDIR`, `-rtDIR`): every suffix of a short option.
fn option_values(option: &str) -> Vec<String> {
    let mut values: Vec<String> = option.split_once('=').map(|(_, v)| v.to_string()).into_iter().collect();
    if !option.starts_with("--") {
        let units = js::units(option);
        values.extend((2..units.len()).map(|from| js::string(&units[from..])));
    }
    values
}

// An operand holding command substitutions is judged by its literal text when every substitution is a plain command line
// in the operand's last path component, where its output can only extend a file name. Any other substitution may name a
// directory, so the operand stands for a path no build directory excuses.
fn literal_operand(operand: &str) -> String {
    if !SUBSTITUTION_MARK.is_match(operand) {
        return operand.to_string();
    }
    let literal = SUBSTITUTION.replace_all(operand, |found: &Captures| {
        let Some(span) = found.get(0) else { return String::new() };
        let text = span.as_str();
        let body = if text.starts_with('`') { &text[1..text.len() - 1] } else { &text[2..text.len() - 1] };
        if PLAIN_COMMAND.is_match(body) && !operand[span.end()..].contains(['\\', '/']) {
            LITERAL_NAME_PART.to_string()
        } else {
            text.to_string()
        }
    });
    if SUBSTITUTION_MARK.is_match(&literal) { SUBSTITUTED_OPERAND.to_string() } else { literal.into_owned() }
}

// PowerShell reads `-Name` or `-Name:value`; a word that is no parameter stays whole. Elsewhere the POSIX rules apply.
fn option_operands(token: &CopyToken, powershell: bool) -> Vec<String> {
    if !powershell {
        return option_values(&token.v);
    }
    match parameter_token(token) {
        Some(parameter) => parameter.value.into_iter().collect(),
        None => vec![token.v.clone()],
    }
}

/// Every operand as a path a call might write, plus the names a directory operand could receive.
fn every_operand(tokens: &[CopyToken], powershell: bool) -> Vec<String> {
    tokens
        .iter()
        .flat_map(|t| if is_option(t) { option_operands(t, powershell) } else { vec![t.v.clone()] })
        .filter(|p| !p.is_empty())
        .flat_map(|p| {
            let literal = literal_operand(&p);
            let beneath = format!("{}/{ANY_SOURCE_NAME}", strip_slash(&literal));
            [literal, beneath]
        })
        .collect()
}

// The cp operands written as globs whose expansion cannot move the destination: only glob characters made them impure,
// they start with a literal, and none is the last operand, which stays the destination.
fn glob_sources(tool: &str, tokens: &[CopyToken]) -> Vec<usize> {
    if !tool.eq_ignore_ascii_case("cp") {
        return Vec::new();
    }
    let target_option = tokens.iter().any(|t| TARGET_OPTION.is_match(&t.v));
    let last = if target_option { None } else { tokens.iter().rposition(|t| !is_option(t)) };
    let written_as_glob = |t: &CopyToken| {
        t.glob && !t.other && !t.quoted && !is_option(t) && !t.v.starts_with(['*', '?', '[', ']'])
    };
    let found = tokens.iter().enumerate().filter(|(i, t)| Some(*i) != last && written_as_glob(t));
    found.map(|(i, _)| i).collect()
}

/// What the call `tool` with the argument text `args` may write. `tool` is cp, mv, Copy-Item, Move-Item or another copying
/// word, which is never proven.
pub fn copy_targets(tool: &str, args: &str) -> CopyTargets {
    let powershell = PS_TOOL.is_match(tool);
    let text = if powershell { args.to_string() } else { expand_braces(args) };
    let (tokens, open) = tokenize(&text, powershell);
    let globs = if powershell { Vec::new() } else { glob_sources(tool, &tokens) };
    let plain = !open && tokens.iter().enumerate().all(|(i, t)| !t.impure || globs.contains(&i));
    let supported = powershell || GNU_TOOL.is_match(tool);
    let glob_names: HashSet<String> = globs.iter().map(|&i| tokens[i].v.clone()).collect();
    let proven = match (plain && supported, powershell) {
        (false, _) => None,
        (true, true) => ps_proven(&tokens),
        (true, false) => gnu_proven(tool, &tokens, &glob_names),
    };
    let writes = if proven.is_some() { Vec::new() } else { every_operand(&tokens, powershell) };
    CopyTargets { proven, writes }
}
