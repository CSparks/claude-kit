//! `q`'s reading verbs, each with the options its parser knows. An option `q` does not know files a ticket, and
//! `gates --draft` writes a file, so nothing else is taken. `q` itself writes only its cache and its search log.

/// The verb, its switches and the options that take the next word.
type Verb = (&'static str, &'static [&'static str], &'static [&'static str]);

const SEARCH_SWITCHES: &[&str] = &[
    "--exact", "--fuzzy", "--multiline", "--not-test", "--not-tests", "--regex", "--test", "--tests", "-E", "-U", "-c", "-i", "-l", "-n", "-o", "-w",
];
const SEARCH_VALUED: &[&str] = &[
    "--dir", "--glob", "--include", "--kind", "--lang", "--limit", "--not-path", "--path", "--project", "--registry", "--repo", "--type", "-A", "-B",
    "-C", "-g",
];
const SCOPE: &[&str] = &["--project", "--scope"];

const VERBS: &[Verb] = &[
    ("code", SEARCH_SWITCHES, SEARCH_VALUED),
    ("sym", SEARCH_SWITCHES, SEARCH_VALUED),
    ("file", SEARCH_SWITCHES, SEARCH_VALUED),
    ("fts", &["--any"], &["--limit", "--project", "--scope"]),
    ("show", &[], SCOPE),
    ("open", &[], &["--limit", "--status"]),
    ("recent", &[], &["--limit"]),
    ("trail", &[], &[]),
    ("governing", &[], &[]),
    ("doc-trail", &[], &[]),
    ("lines", &["--count", "-c"], &["--limit", "--range"]),
    ("value", &[], &["--limit"]),
    ("gates", &[], &["--check", "--check-text"]),
];

pub fn reads(args: &[String]) -> bool {
    let Some((verb, rest)) = args.split_first() else { return false };
    let Some((_, switches, valued)) = VERBS.iter().find(|(name, ..)| name == verb) else { return false };
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let arg = arg.as_str();
        // Every word after `--` is search text.
        if arg == "--" {
            return true;
        }
        let known = if valued.contains(&arg) {
            rest.next().is_some_and(|value| !value.starts_with('-'))
        } else {
            !arg.starts_with('-') || switches.contains(&arg)
        };
        if !known {
            return false;
        }
    }
    true
}
