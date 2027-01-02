//! The options of a `t` command line. They may stand anywhere among the words.

/// Options that stand alone.
const SWITCHES: [(&str, &str); 11] = [
    ("--sync", "sync"),
    ("--check", "check"),
    ("--human", "human"),
    ("--lapsed", "lapsed"),
    ("--append", "append"),
    ("--all", "all"),
    ("--replace", "replace"),
    ("--add", "add"),
    ("--remove", "remove"),
    ("--skip", "skip"),
    ("--help", "help"),
];
/// Options that take the next word.
const VALUED: [(&str, &str); 47] = [
    ("--id", "id"),
    ("--topic", "topic"),
    ("--tier", "tier"),
    ("--act", "act"),
    ("--project", "project"),
    ("--reader", "reader"),
    ("--gate", "gate"),
    ("--source", "source"),
    ("--note", "note"),
    ("--fixed-commit", "fixedCommit"),
    ("--remaining", "remaining"),
    ("--priority", "priority"),
    ("--author", "author"),
    ("--agent", "agent"),
    ("--session", "session"),
    ("--by", "by"),
    ("--root", "root"),
    ("--file", "file"),
    ("--from", "from"),
    ("--section", "section"),
    ("--description", "description"),
    ("--body", "body"),
    ("--links", "links"),
    ("--answerable-by", "answerableBy"),
    ("--drop", "drop"),
    ("--status-to", "statusTo"),
    ("--promoted", "promoted"),
    ("--summary", "summary"),
    ("--title", "title"),
    ("--type", "type"),
    ("--not-dup", "notDup"),
    ("--since", "since"),
    ("--regressed-from", "regressedFrom"),
    ("--causing-commit", "causingCommit"),
    ("--no-trail-check", "noTrailCheck"),
    ("--ticket", "ticket"),
    ("--no-work", "noWork"),
    ("--supersedes", "supersedes"),
    ("--signs", "signs"),
    ("--amends", "amends"),
    ("--drop-supersedes", "dropSupersedes"),
    ("--decided-by", "decidedBy"),
    ("--reason", "reason"),
    ("--run", "run"),
    ("--do", "do"),
    ("--elsewhere", "elsewhere"),
    ("--owner", "owner"),
];
const NO_REASON: &str = "(no reason given)";

/// The options given, by name, in the order each first stood. The last value of one given twice holds.
#[derive(Debug, Default)]
pub struct Flags {
    given: Vec<(&'static str, String)>,
    pub fix: Option<(String, String)>,
}

impl Flags {
    /// The one option `name`, as if it had been typed.
    pub fn of(name: &'static str, value: &str) -> Flags {
        Flags { given: vec![(name, value.to_string())], fix: None }
    }

    fn set(&mut self, name: &'static str, value: String) {
        match self.given.iter_mut().find(|(known, _)| *known == name) {
            Some((_, held)) => *held = value,
            None => self.given.push((name, value)),
        }
    }

    pub fn is_given(&self, name: &str) -> bool {
        self.given.iter().any(|(known, _)| *known == name)
    }

    /// The value as it stands, "" for an option that ended the line.
    pub fn raw(&self, name: &str) -> Option<&str> {
        self.given.iter().find(|(known, _)| *known == name).map(|(_, value)| value.as_str())
    }

    /// The value, `None` when it is empty too.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.raw(name).filter(|value| !value.is_empty())
    }

    /// The parts of a value written with commas.
    pub fn list(&self, name: &str) -> Vec<String> {
        let parts = self.raw(name).unwrap_or_default().split(',').map(kit_base::jstext::trim);
        parts.filter(|part| !part.is_empty()).map(str::to_string).collect()
    }

    /// The first option given that `known` does not name.
    pub fn stray(&self, known: &[&str]) -> Option<&'static str> {
        self.given.iter().map(|(name, _)| *name).find(|name| !known.contains(name))
    }
}

fn named(table: &[(&'static str, &'static str)], arg: &str) -> Option<&'static str> {
    table.iter().find(|(option, _)| *option == arg).map(|(_, name)| *name)
}

/// The options, and the words that are none. The error is the line to print for an option `t` does not have.
pub fn parse(args: &[String]) -> Result<(Flags, Vec<String>), String> {
    let (mut flags, mut words) = (Flags::default(), Vec::new());
    let mut left = args.iter();
    while let Some(arg) = left.next() {
        if arg == "--help" {
            words.push(arg.clone());
        } else if let Some(name) = named(&SWITCHES, arg) {
            flags.set(name, "true".to_string());
        } else if let Some(name) = named(&VALUED, arg) {
            let value = left.next().cloned().unwrap_or_default();
            flags.set(name, if name == "noTrailCheck" && value.is_empty() { NO_REASON.to_string() } else { value });
        } else if arg == "--fix" {
            let (Some(old), Some(new)) = (left.next(), left.next()) else { return Err("t: --fix takes <old> <new>".to_string()) };
            flags.fix = Some((old.clone(), new.clone()));
            flags.set("fix", String::new());
        } else if arg.starts_with("--") {
            return Err(format!("t: unknown flag {arg}"));
        } else {
            words.push(arg.clone());
        }
    }
    Ok((flags, words))
}
