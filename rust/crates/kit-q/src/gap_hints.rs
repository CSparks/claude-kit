//! What to write instead of an option a verb does not take (scripts/q-gap.mjs).

use crate::flags::parse;

/// Options of other tools and other verbs, with the form this one takes.
const HINTS: &[(&str, &str, &str)] = &[
    ("fts", "--path", "q fts searches the work store (tickets, decisions, notes) and has no path scope; to search files under a path use `q code <text> --path <dir>`."),
    ("code", "--head-limit", "q code caps its hits with --limit N (--limit 0 for all); there is no --head-limit."),
    ("code", "--ignore-case", "For a search that ignores case use -i."),
    ("code", "--word-regexp", "For whole words only use -w."),
    ("code", "--extended-regexp", "For a regular expression use --regex."),
    ("code", "--files-with-matches", "For file names only use -l."),
    ("code", "--count", "For hit counts use -c."),
    ("code", "--only-matching", "For the matched text only use -o."),
    ("code", "--context", "For lines around each hit use -C N."),
];

enum Form {
    Switch,
    Value,
}

/// What a bare option is to the parser: a switch leaves the word after it as search text.
fn form(name: &str) -> Option<Form> {
    let (text, flags) = parse(&[name.to_string(), "x".to_string()]);
    match (flags.unknown.is_empty(), text.is_empty()) {
        (false, _) => None,
        (true, false) => Some(Form::Switch),
        (true, true) => Some(Form::Value),
    }
}

/// The advice for `flag`, `None` when this search simply lacks it.
pub fn hint(verb: &str, flag: &str) -> Option<String> {
    let name = flag.split('=').next().unwrap_or(flag);
    if let Some((_, _, text)) = HINTS.iter().find(|(of, option, _)| *of == verb && *option == name) {
        return Some(text.to_string());
    }
    let (_, value) = flag.split_once('=')?;
    Some(match form(name)? {
        Form::Switch => format!("{name} is a switch and takes no value: write {name} alone to turn it on, leave it out to keep it off."),
        Form::Value => format!("Separate the value with a space: write `{name} {value}`."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_of_another_tool_is_met_with_the_form_this_one_takes() {
        assert_eq!(hint("code", "--count=3").unwrap(), "For hit counts use -c.");
        assert!(hint("code", "-w=false").unwrap().contains("is a switch"));
        assert_eq!(hint("code", "-A=3").unwrap(), "Separate the value with a space: write `-A 3`.");
        assert_eq!((hint("code", "--nope"), hint("code", "--nope=1"), hint("sym", "--count")), (None, None, None));
    }
}
