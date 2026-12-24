//! The command line of `patch`, `git apply` and `git am`, read as getopt reads it: short letters in clusters with glued
//! values, long options with `=` or a following value, and any unique prefix of a long name.

/// The options one tool takes. A long name stands in one list; a short letter in `aliases` answers to its long name.
pub(super) struct Grammar {
    flags: &'static [&'static str],
    values: &'static [&'static str],
    optional: &'static [&'static str],
    short_flags: &'static str,
    short_values: &'static str,
    short_optional: &'static str,
    aliases: &'static [(char, &'static str)],
}

pub(super) const PATCH: Grammar = Grammar {
    flags: &[
        "backup", "context", "ed", "remove-empty-files", "force", "ignore-whitespace", "normal", "forward", "posix",
        "reverse", "quiet", "silent", "batch", "set-time", "unified", "version", "verbose", "set-utc", "dry-run",
        "binary", "follow-symlinks", "backup-if-mismatch", "no-backup-if-mismatch", "help", "check",
    ],
    values: &[
        "prefix", "directory", "ifdef", "fuzz", "get", "input", "output", "strip", "quoting-style", "reject-file",
        "version-control", "debug", "reject-format", "read-only", "suffix", "basename-prefix",
    ],
    optional: &["merge"],
    short_flags: "bcCeEflnNRstTuvZ",
    short_values: "BdDFgioprVYzx",
    short_optional: "",
    aliases: &[('d', "directory"), ('i', "input"), ('o', "output"), ('p', "strip"), ('C', "check")],
};

pub(super) const GIT: Grammar = Grammar {
    flags: &[
        "stat", "numstat", "summary", "check", "index", "cached", "intent-to-add", "3way", "apply", "no-add",
        "reverse", "unidiff-zero", "reject", "verbose", "quiet", "recount", "inaccurate-eof", "ignore-space-change",
        "ignore-whitespace", "allow-empty", "allow-binary-replacement", "binary", "unsafe-paths", "allow-overlap",
        "ours", "theirs", "union", "abort", "quit", "skip", "continue", "resolved", "signoff", "keep",
        "keep-non-patch", "keep-cr", "scissors", "message-id", "utf8", "interactive", "committer-date-is-author-date",
        "ignore-date", "no-verify", "keep-redundant-commits",
    ],
    values: &[
        "directory", "exclude", "include", "whitespace", "build-fake-ancestor", "patch-format", "quoted-cr", "empty",
        "resolvemsg",
    ],
    optional: &["show-current-patch", "gpg-sign"],
    short_flags: "vqRz3Nksiumbcrn",
    short_values: "pC",
    short_optional: "S",
    aliases: &[('p', "strip"), ('R', "reverse")],
};

const NEGATION: &str = "no-";

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub flags: Vec<String>,
    /// The flags written out in full and alone: the only spellings that may switch judging off.
    pub exact: Vec<String>,
    pub values: Vec<(String, String)>,
    pub operands: Vec<String>,
    /// The first option the grammar does not hold.
    pub unknown: Option<String>,
}

impl Line {
    pub(super) fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }

    pub(super) fn has_exact(&self, name: &str) -> bool {
        self.exact.iter().any(|f| f == name)
    }

    /// Every value given to `name`, in order.
    pub(super) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.values.iter().filter(move |(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub(super) fn last<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.all(name).last()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Takes {
    Nothing,
    Value,
    Optional,
}

impl Grammar {
    // The exact name, else the one name it is a prefix of.
    fn long(&self, name: &str) -> Option<(&'static str, Takes)> {
        let lists = [(self.flags, Takes::Nothing), (self.values, Takes::Value), (self.optional, Takes::Optional)];
        let all = || lists.iter().flat_map(|(list, takes)| list.iter().map(move |n| (*n, *takes)));
        if let Some(exact) = all().find(|(n, _)| *n == name) {
            return Some(exact);
        }
        let mut begun = all().filter(|(n, _)| !name.is_empty() && n.starts_with(name));
        let first = begun.next()?;
        begun.next().is_none().then_some(first)
    }

    fn alias(&self, letter: char) -> String {
        self.aliases.iter().find(|(c, _)| *c == letter).map_or_else(|| letter.to_string(), |(_, n)| (*n).to_string())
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
            match grammar.long(name) {
                Some((name, Takes::Value)) => {
                    let value = glued.or_else(|| rest.next().cloned()).unwrap_or_default();
                    out.values.push((name.to_string(), value));
                }
                Some((full, _)) => {
                    if full == name {
                        out.exact.push(full.to_string());
                    }
                    out.flags.push(full.to_string());
                }
                None => {
                    let negated = name.strip_prefix(NEGATION).and_then(|n| grammar.long(n));
                    if negated.is_none() {
                        out.unknown.get_or_insert_with(|| arg.clone());
                    }
                }
            }
        } else if arg.len() > 1 && arg.starts_with('-') {
            for (at, letter) in arg.char_indices().skip(1) {
                let glued = &arg[at + letter.len_utf8()..];
                if grammar.short_values.contains(letter) {
                    let value = if glued.is_empty() { rest.next().cloned().unwrap_or_default() } else { glued.into() };
                    out.values.push((grammar.alias(letter), value));
                    break;
                }
                if grammar.short_optional.contains(letter) {
                    break;
                }
                if !grammar.short_flags.contains(letter) {
                    out.unknown.get_or_insert_with(|| arg.clone());
                    break;
                }
                if arg.len() == 2 {
                    out.exact.push(grammar.alias(letter));
                }
                out.flags.push(grammar.alias(letter));
            }
        } else {
            out.operands.push(arg.clone());
        }
    }
    out
}
