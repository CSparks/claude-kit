//! A write path that starts with the OS temp variable reads as the folder the variable holds. The expansion fails closed:
//! the path stays as written unless the shell that reads it spells the variable this way, the command names the variable
//! only as the plain leading reference of a path, and nothing in it can have changed the variable.

use std::sync::LazyLock;

use kit_base::Env;

use crate::js::SPACE_CLASS;

const NAMES: [&str; 3] = ["TEMP", "TMP", "TMPDIR"];

struct Spelling {
    shell: &'static str,
    /// A reference to the name (or names) put in place of `N`.
    reference: &'static str,
    flags: &'static str,
}

const SPELLINGS: [Spelling; 3] = [
    Spelling { shell: "bash", reference: r"\$\{(N)\}|\$(N)", flags: "" },
    Spelling { shell: "powershell", reference: r"\$env:(N)|\$\{env:(N)\}", flags: "(?i)" },
    Spelling { shell: "cmd", reference: r"%(N)%", flags: "(?i)" },
];

struct Compiled {
    leading: fancy_regex::Regex,
    /// One per entry of `NAMES`.
    plain: Vec<fancy_regex::Regex>,
}

fn fancy(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

fn plain_pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static COMPILED: LazyLock<Vec<Compiled>> = LazyLock::new(|| {
    SPELLINGS
        .iter()
        .map(|spelling| {
            let flags = spelling.flags;
            let reference = |name: &str| spelling.reference.replace('N', name);
            let leading = fancy(&format!(r"{flags}^(?:{})(?=[/\\]|$)", reference(&NAMES.join("|"))));
            let plain = NAMES
                .iter()
                .map(|name| {
                    fancy(&format!(
                        r#"{flags}(?<![^{SPACE_CLASS}">])(?:{})(?=[/\\"{SPACE_CLASS};&|)]|$)(?![ \t]*[-+*/]?=)"#,
                        reference(name)
                    ))
                })
                .collect();
            Compiled { leading, plain }
        })
        .collect()
});

// Matched against the lower-cased command. Code that builds a name or a command at run time can bind the variable
// without spelling it; eval and source count only where a command word may stand.
static DYNAMIC: LazyLock<regex::Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    plain_pattern(&format!(
        "(?:^|[;&|(){{'\"`\n]|(?-u:\\b)(?:then|do|else|time|command|builtin|exec|sudo|xargs)[{s}])[ \t]*(?:eval|source)(?:[{s}]|$)\
         |(?:^|[;&|(\n])[ \t]*\\.[{s}]\
         |\\$\\{{!\
         |(?-u:\\b)(?:declare|typeset|local)[{s}]+-(?-u:\\w)*n(?-u:\\b)\
         |(?-u:\\b)nameref(?-u:\\b)\
         |(?-u:\\b)(?:invoke-expression|iex|set-variable|sv|new-variable|nv)(?-u:\\b)"
    ))
});
static ENVIRONMENT_EDIT: LazyLock<regex::Regex> =
    LazyLock::new(|| plain_pattern(r"setenvironmentvariable|set-item|(?-u:\b)setx(?-u:\b)"));
// Text after the leading reference that expands again leaves the folder unknown.
static EXPANSION: LazyLock<regex::Regex> = LazyLock::new(|| plain_pattern(r"[$`%]|[<>]\("));

/// The command runs text it builds or names a variable by reference, so it can set one without spelling it.
pub fn may_rebind(command: &str) -> bool {
    DYNAMIC.is_match(&command.to_ascii_lowercase())
}

/// `name` standing alone, whatever its case.
fn mentions_name(text: &str, name: &str) -> bool {
    let text = text.to_ascii_uppercase();
    let word = |b: Option<&u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    let bytes = text.as_bytes();
    bytes.windows(name.len()).enumerate().any(|(at, found)| {
        found == name.as_bytes() && !word(at.checked_sub(1).and_then(|i| bytes.get(i))) && !word(bytes.get(at + name.len()))
    })
}

/// `path` with its leading temp variable replaced by the folder it names, else `path`. `shell` is `bash`, `powershell`
/// or `cmd`; any other value expands nothing.
pub fn expand_temp_variable(path: &str, command: &str, shell: &str, env: &Env) -> String {
    let unchanged = path.to_string();
    let Some(spelling) = SPELLINGS.iter().position(|s| s.shell == shell) else { return unchanged };
    let compiled = &COMPILED[spelling];
    let Ok(Some(found)) = compiled.leading.captures(path) else { return unchanged };
    let (Some(whole), Some(name)) = (found.get(0), (1..found.len()).find_map(|i| found.get(i))) else { return unchanged };
    let rest = &path[whole.end()..];
    let name = name.as_str().to_ascii_uppercase();
    let Some(at) = NAMES.iter().position(|n| *n == name) else { return unchanged };
    if EXPANSION.is_match(rest) {
        return unchanged;
    }
    // Any way of naming the variable but a plain reference that opens a path leaves the bare name behind.
    let Ok(without) = compiled.plain[at].try_replacen(command, 0, " ") else { return unchanged };
    let lower = command.to_ascii_lowercase();
    if mentions_name(&without, NAMES[at]) || ENVIRONMENT_EDIT.is_match(&lower) || may_rebind(command) {
        return unchanged;
    }
    let folder = env
        .non_empty(&name)
        .or_else(|| env.non_empty(&name.to_ascii_lowercase()))
        .map_or_else(|| env.temp_dir(), str::to_string)
        .replace('\\', "/");
    format!("{}{rest}", folder.trim_end_matches('/'))
}
