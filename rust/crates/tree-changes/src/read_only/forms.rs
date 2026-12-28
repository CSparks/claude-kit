//! The commands that are proven to read, each with every option it may be given. An option not written here proves
//! nothing.

use std::sync::LazyLock;

use kit_shell::git_subcommand::git_command;
use regex::Regex;

/// What one command may be given: single letters that stand alone, single letters that take a value, long options
/// (one ending in `=` takes any value), letters whose value is only ever attached, and whether `-12` is a count. A
/// value given as its own word never starts with `-`.
struct Options {
    alone: &'static str,
    valued: &'static str,
    attached: &'static str,
    long: &'static [&'static str],
    count: bool,
}

const NONE: Options = Options { alone: "", valued: "", attached: "", long: &[], count: false };
const CAT: Options = Options { alone: "AEnTbs", ..NONE };
const ENDS: Options = Options { alone: "qv", valued: "nc", count: true, ..NONE };
const WC: Options = Options { alone: "Lclmw", long: &["--bytes", "--chars", "--lines", "--max-line-length", "--words"], ..NONE };
const LS: Options = Options { alone: "1AFGRSXadghiloprstv", long: &["--all", "--almost-all", "--color", "--color=", "--sort=", "--time-style="], ..NONE };
const PWD: Options = Options { alone: "LP", ..NONE };
const CUT: Options = Options { alone: "ns", valued: "bcdf", long: &["--bytes=", "--characters=", "--complement", "--delimiter=", "--fields=", "--output-delimiter="], ..NONE };
const UNIQ: Options = Options { alone: "cdiuz", valued: "fsw", long: &["--count"], ..NONE };
const SORT: Options = Options {
    alone: "MVbcdfghinrsu",
    valued: "kt",
    long: &["--field-separator=", "--key=", "--numeric-sort", "--reverse", "--unique", "--version-sort"],
    ..NONE
};
const GREP: Options = Options {
    alone: "EFGHILPRacehilnoqrsvwxz",
    valued: "ABCefm",
    long: &[
        "--after-context=", "--before-context=", "--color", "--color=", "--context=", "--count", "--exclude-dir=", "--exclude=",
        "--extended-regexp", "--files-with-matches", "--fixed-strings", "--ignore-case", "--include=", "--invert-match", "--line-number",
        "--max-count=", "--no-filename", "--only-matching", "--recursive", "--word-regexp",
    ],
    count: true,
    ..NONE
};
const RG: Options = Options {
    alone: "FHINSUcilnosvwx",
    valued: "ABCMTegmt",
    long: &[
        "--color=", "--count", "--files", "--files-with-matches", "--fixed-strings", "--glob=", "--hidden", "--ignore-case", "--line-number",
        "--max-columns=", "--max-count=", "--no-heading", "--no-ignore", "--no-line-number", "--smart-case", "--sort=", "--type-not=", "--type=",
    ],
    ..NONE
};

/// `log`, `show` and `diff`.
const GIT_HISTORY: Options = Options {
    alone: "Mpqsuw",
    valued: "GSn",
    attached: "U",
    long: &[
        "--abbrev-commit", "--all", "--author=", "--cached", "--count", "--date=", "--decorate", "--diff-filter=", "--find-renames",
        "--first-parent", "--follow", "--format=", "--graph", "--grep=", "--max-count=", "--name-only", "--name-status", "--no-color",
        "--no-decorate", "--no-merges", "--no-renames", "--numstat", "--oneline", "--patch", "--pretty=", "--reverse", "--short",
        "--shortstat", "--since=", "--staged", "--stat", "--stat=", "--unified=", "--until=",
    ],
    count: true,
};
const GIT_STATUS: Options = Options { alone: "bs", attached: "u",long: &["--branch", "--ignored", "--porcelain", "--porcelain=v1", "--short", "--untracked-files="], ..NONE };
const GIT_REV_PARSE: Options = Options {
    alone: "q",
    long: &["--abbrev-ref", "--git-dir", "--is-inside-work-tree", "--quiet", "--short", "--short=", "--show-toplevel", "--verify"],
    ..NONE
};
const GIT_LS_FILES: Options = Options {
    alone: "cdmos",
    long: &["--cached", "--deleted", "--error-unmatch", "--exclude-standard", "--modified", "--others", "--stage"],
    ..NONE
};
const GIT_BLAME: Options = Options { alone: "lpsw", valued: "L", long: &["--porcelain"], ..NONE };

const FIND_TAKES: &[&str] = &["-iname", "-ipath", "-maxdepth", "-mindepth", "-mmin", "-mtime", "-name", "-newer", "-newermt", "-path", "-size", "-type"];
const FIND_ALONE: &[&str] = &["!", "-a", "-and", "-empty", "-not", "-o", "-or", "-print"];
const BUILDS_ALONE: &[&str] = &["--failed", "--log"];
const BUILDS_TAKES: &[&str] = &["--result", "--since", "--wait"];

/// A PowerShell command, its switches and the parameters that take a value.
type Cmdlet = (&'static str, &'static [&'static str], &'static [&'static str]);
const CMDLETS: &[Cmdlet] = &[
    ("get-content", &["-raw"], &["-encoding", "-head", "-literalpath", "-path", "-tail", "-totalcount"]),
    ("get-childitem", &["-directory", "-file", "-force", "-name", "-recurse"], &["-depth", "-exclude", "-filter", "-include", "-literalpath", "-path"]),
    ("select-string", &["-allmatches", "-casesensitive", "-list", "-notmatch", "-quiet", "-simplematch"], &["-context", "-literalpath", "-path", "-pattern"]),
    ("select-object", &["-unique"], &["-expandproperty", "-first", "-last", "-property", "-skip"]),
    ("measure-object", &["-average", "-character", "-line", "-maximum", "-minimum", "-sum", "-word"], &["-property"]),
];

/// Line ranges and line matches, printed.
static SED_PRINTS: LazyLock<Regex> = LazyLock::new(|| {
    let address = r"(?:[0-9]+|\$|/(?:\\.|[^/\\\n])*/)";
    let print = format!(r"{address}(?:,{address})?p");
    Regex::new(&format!(r"^{print}(?:; ?{print})*;?$")).expect("a fixed pattern")
});

/// Formats without `%n`, which writes a variable.
static PRINTF_FORMAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[^%]|%%|%-?[0-9.]*[sdq])*$").expect("a fixed pattern"));

/// The operands of `args`, None at an option `options` does not hold.
fn operands<'a>(args: &'a [String], options: &Options) -> Option<Vec<&'a String>> {
    let (mut found, mut rest, mut ended) = (Vec::new(), args.iter(), false);
    while let Some(arg) = rest.next() {
        if ended || !arg.starts_with('-') || arg == "-" {
            found.push(arg);
        } else if arg == "--" {
            ended = true;
        } else if arg.starts_with("--") {
            options.long.iter().any(|one| arg == one || (one.ends_with('=') && arg.starts_with(one))).then_some(())?;
        } else if !(options.count && arg[1..].chars().all(|c| c.is_ascii_digit())) {
            for (at, letter) in arg.char_indices().skip(1) {
                if options.valued.contains(letter) {
                    if at + letter.len_utf8() == arg.len() {
                        rest.next().filter(|value| !value.starts_with('-'))?;
                    }
                    break;
                }
                if options.attached.contains(letter) {
                    break;
                }
                options.alone.contains(letter).then_some(())?;
            }
        }
    }
    Some(found)
}

fn takes(args: &[String], options: &Options) -> bool {
    operands(args, options).is_some()
}

fn sed_prints(args: &[String]) -> bool {
    let (mut quiet, mut script) = (false, None);
    for arg in args {
        match arg.as_str() {
            "-n" => quiet = true,
            "-nE" | "-En" => quiet = true,
            "-E" => {}
            other if other.starts_with('-') => return false,
            other => {
                script.get_or_insert(other);
            }
        }
    }
    quiet && script.is_some_and(|script| SED_PRINTS.is_match(script))
}

/// Start folders, then tests and `-print`.
fn find_lists(args: &[String]) -> bool {
    let mut rest = args.iter().skip_while(|arg| !arg.starts_with('-') && *arg != "!");
    while let Some(arg) = rest.next() {
        let known = FIND_ALONE.contains(&arg.as_str()) || (FIND_TAKES.contains(&arg.as_str()) && rest.next().is_some());
        if !known {
            return false;
        }
    }
    true
}

fn git_reads(args: &[String]) -> bool {
    let parsed = git_command(args);
    let Some(at) = args.len().checked_sub(parsed.args.len() + 1) else { return false };
    let globals = parsed.options.iter().all(|option| match option.flag.as_str() {
        "-C" => !option.value.is_empty(),
        "--no-pager" => option.value.is_empty(),
        _ => false,
    });
    // The parser reads a quoted or escaped subcommand as the shell does; only one written plainly is taken.
    if !globals || args[at] != parsed.sub {
        return false;
    }
    let rest = &parsed.args;
    match parsed.sub.as_str() {
        "log" | "show" | "diff" => takes(rest, &GIT_HISTORY),
        "status" => takes(rest, &GIT_STATUS),
        "rev-parse" => takes(rest, &GIT_REV_PARSE),
        "ls-files" => takes(rest, &GIT_LS_FILES),
        "blame" => takes(rest, &GIT_BLAME),
        "branch" => rest.len() == 1 && rest[0] == "--show-current",
        _ => false,
    }
}

fn builds_reads(args: &[String]) -> bool {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let known = if BUILDS_TAKES.contains(&arg.as_str()) { rest.next().is_some() } else { BUILDS_ALONE.contains(&arg.as_str()) || !arg.starts_with('-') };
        if !known {
            return false;
        }
    }
    true
}

/// A bash command that reads.
pub fn bash_reads(name: &str, args: &[String]) -> bool {
    match name {
        "cat" => takes(args, &CAT),
        "head" | "tail" => takes(args, &ENDS),
        "wc" => takes(args, &WC),
        "ls" => takes(args, &LS),
        "pwd" => takes(args, &PWD),
        "echo" | "true" => true,
        // `-v` writes a variable.
        "printf" => args.iter().find(|arg| *arg != "--").is_some_and(|format| !format.starts_with('-') && PRINTF_FORMAT.is_match(format)),
        "cut" => takes(args, &CUT),
        "uniq" => operands(args, &UNIQ).is_some_and(|files| files.len() <= 1),
        "sort" => takes(args, &SORT),
        "grep" => takes(args, &GREP),
        "rg" => takes(args, &RG),
        "sed" => sed_prints(args),
        "find" => find_lists(args),
        "git" => git_reads(args),
        "builds" => builds_reads(args),
        _ => false,
    }
}

/// A PowerShell command that reads.
pub fn powershell_reads(name: &str, args: &[String]) -> bool {
    if name == "git" {
        return git_reads(args);
    }
    let name = name.to_ascii_lowercase();
    let Some((_, switches, valued)) = CMDLETS.iter().find(|(cmdlet, ..)| *cmdlet == name) else { return false };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg.starts_with('-') {
            let flag = arg.to_ascii_lowercase();
            if !(switches.contains(&flag.as_str()) || (valued.contains(&flag.as_str()) && rest.next().is_some())) {
                return false;
            }
        }
    }
    true
}
