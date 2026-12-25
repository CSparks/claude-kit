//! The options of `sort`, `uniq`, `rg` and `tree` that only read. An option that is not listed counts as writing a file
//! or running a program, so `-o`, `--compress-program`, `--pre` and every abbreviation of them do.

/// One reader's read-only options.
pub(super) struct Options {
    /// Single letters that take no value, and those that take one.
    short: &'static str,
    short_valued: &'static str,
    /// Long names that take no value, and those that take one.
    long: &'static [&'static str],
    long_valued: &'static [&'static str],
    /// Whole single-dash words, as PowerShell's alias of the name takes them.
    words: &'static [&'static str],
}

pub(super) const SORT: Options = Options {
    short: "bcCdfghimMnrRsuVz",
    short_valued: "ktST",
    long: &[
        "ignore-leading-blanks", "dictionary-order", "ignore-case", "general-numeric-sort", "ignore-nonprinting",
        "month-sort", "human-numeric-sort", "numeric-sort", "random-sort", "reverse", "version-sort", "check", "merge",
        "stable", "unique", "zero-terminated", "debug", "help", "version",
    ],
    long_valued: &[
        "key", "field-separator", "buffer-size", "temporary-directory", "parallel", "batch-size", "sort",
        "random-source", "files0-from",
    ],
    words: &["-Descending", "-Property", "-Unique"],
};

pub(super) const UNIQ: Options = Options {
    short: "cdDiuz",
    short_valued: "fsw",
    long: &["count", "repeated", "all-repeated", "group", "ignore-case", "unique", "zero-terminated", "help", "version"],
    long_valued: &["skip-fields", "skip-chars", "check-chars"],
    words: &[],
};

pub(super) const RG: Options = Options {
    short: "abcFHhiIlLnNopPqsSuUvVwx0.",
    short_valued: "ABCdeEfgjmMrtT",
    long: &[
        "line-number", "no-line-number", "ignore-case", "smart-case", "case-sensitive", "word-regexp", "line-regexp",
        "invert-match", "fixed-strings", "pcre2", "multiline", "multiline-dotall", "files-with-matches",
        "files-without-match", "count", "count-matches", "only-matching", "quiet", "with-filename", "no-filename",
        "heading", "no-heading", "text", "hidden", "no-ignore", "no-ignore-vcs", "no-ignore-parent", "no-ignore-dot",
        "no-messages", "unrestricted", "follow", "null", "pretty", "json", "stats", "files", "type-list", "column",
        "no-column", "byte-offset", "vimgrep", "trim", "crlf", "one-file-system", "no-config", "help", "version",
    ],
    long_valued: &[
        "regexp", "file", "glob", "iglob", "type", "type-not", "type-add", "after-context", "before-context", "context",
        "max-count", "max-columns", "threads", "replace", "encoding", "max-depth", "maxdepth", "color", "colors", "sort",
        "sortr", "max-filesize", "context-separator", "path-separator", "field-match-separator",
    ],
    words: &[],
};

pub(super) const TREE: Options = Options {
    short: "acACdDfFghilnNpqQrsStuUvxXJ",
    short_valued: "ILP",
    long: &[
        "dirsfirst", "filesfirst", "noreport", "gitignore", "du", "si", "prune", "matchdirs", "ignore-case", "inodes",
        "device", "metafirst", "help", "version",
    ],
    long_valued: &["charset", "filelimit", "timefmt", "sort"],
    words: &[],
};

/// The operands of a call that uses only the listed options; `None` when it uses another, or gives one a value that
/// starts with `-`.
pub(super) fn operands<'a>(args: &'a [String], options: &Options) -> Option<Vec<&'a str>> {
    let mut operands = Vec::new();
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        if word == "--" {
            operands.extend(words.by_ref());
        } else if let Some(long) = word.strip_prefix("--") {
            let (name, value) = long.split_once('=').map_or((long, None), |(n, v)| (n, Some(v)));
            if options.long_valued.contains(&name) {
                if value.or_else(|| words.next()).is_some_and(|v| v.starts_with('-')) {
                    return None;
                }
            } else if !options.long.contains(&name) {
                return None;
            }
        } else if let Some(cluster) = word.strip_prefix('-').filter(|c| !c.is_empty()) {
            // `-5` is the old way to give a count.
            if options.words.contains(&word) || cluster.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            for (at, flag) in cluster.char_indices() {
                if options.short_valued.contains(flag) {
                    let attached = &cluster[at + flag.len_utf8()..];
                    let value = if attached.is_empty() { words.next() } else { Some(attached) };
                    if value.is_some_and(|v| v.starts_with('-')) {
                        return None;
                    }
                    break;
                }
                if !options.short.contains(flag) {
                    return None;
                }
            }
        } else {
            operands.push(word);
        }
    }
    Some(operands)
}
