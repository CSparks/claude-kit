//! The options of `patch`, `git apply` and `git am` in the spellings used in practice. Anything else, an abbreviation or
//! a negation included, is unknown: the call's effect is then not read.

/// What one tool is accepted with. Long names stand without their dashes and are matched whole.
pub(super) struct Grammar {
    flags: &'static [&'static str],
    values: &'static [&'static str],
    short_flags: &'static str,
    short_values: &'static [(char, &'static str)],
}

pub(super) const PATCH: Grammar = Grammar {
    flags: &[
        "forward", "reverse", "quiet", "silent", "force", "batch", "backup", "unified", "ignore-whitespace",
        "remove-empty-files", "dry-run", "verbose", "binary",
    ],
    values: &["strip", "input", "output", "directory", "fuzz"],
    short_flags: "NRsftbulE",
    short_values: &[('p', "strip"), ('i', "input"), ('o', "output"), ('d', "directory"), ('F', "fuzz")],
};

pub(super) const APPLY: Grammar = Grammar {
    flags: &[
        "stat", "numstat", "summary", "check", "index", "cached", "intent-to-add", "3way", "apply", "reverse",
        "reject", "verbose", "quiet", "recount", "unidiff-zero", "ignore-space-change", "ignore-whitespace",
        "allow-empty", "binary",
    ],
    values: &["directory", "whitespace", "exclude", "include"],
    short_flags: "vqRz3N",
    short_values: &[('p', "strip"), ('C', "context")],
};

pub(super) const AM: Grammar = Grammar {
    flags: &[
        "3way", "keep", "keep-cr", "signoff", "quiet", "message-id", "committer-date-is-author-date", "ignore-date",
        "reject", "continue", "resolved", "abort", "skip", "quit", "show-current-patch",
    ],
    values: &["directory", "whitespace", "exclude", "include", "show-current-patch"],
    short_flags: "3kqsmr",
    short_values: &[('p', "strip"), ('C', "context")],
};

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub flags: Vec<String>,
    pub values: Vec<(String, String)>,
    pub operands: Vec<String>,
    /// The first option the grammar does not hold.
    pub unknown: Option<String>,
}

impl Line {
    pub(super) fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    /// Every value given to `name`, in order.
    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.values.iter().filter(move |(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub(super) fn last<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.all(name).last()
    }
}

/// `args` are the words after the tool's name, quotes already dropped.
pub(super) fn parse(args: &[String], grammar: &Grammar) -> Line {
    let mut out = Line::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            out.operands.extend(rest.by_ref().cloned());
        } else if let Some(long) = arg.strip_prefix("--") {
            let (name, glued) = long.split_once('=').map_or((long, None), |(n, v)| (n, Some(v.to_string())));
            if glued.is_none() && grammar.flags.contains(&name) {
                out.flags.push(name.to_string());
            } else if grammar.values.contains(&name) {
                let value = glued.or_else(|| rest.next().cloned()).unwrap_or_default();
                out.values.push((name.to_string(), value));
            } else {
                out.unknown.get_or_insert_with(|| arg.clone());
            }
        } else if arg.len() > 1 && arg.starts_with('-') {
            for (at, letter) in arg.char_indices().skip(1) {
                if let Some((_, name)) = grammar.short_values.iter().find(|(c, _)| *c == letter) {
                    let glued = &arg[at + letter.len_utf8()..];
                    let value = if glued.is_empty() { rest.next().cloned().unwrap_or_default() } else { glued.into() };
                    out.values.push(((*name).to_string(), value));
                    break;
                }
                if !grammar.short_flags.contains(letter) {
                    out.unknown.get_or_insert_with(|| arg.clone());
                    break;
                }
                out.flags.push(letter.to_string());
            }
        } else {
            out.operands.push(arg.clone());
        }
    }
    out
}
