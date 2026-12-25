//! Proves that a node or python body cannot run a command. An exact grammar, not a filter: true only for text that is
//! ASCII, holds no line continuation, imports only through whole-line statements naming allowlisted modules, and uses no
//! name that reaches a command by reflection. The rules read the raw text, so a form hidden in a string is seen.
//!
//! Every pattern but the continuation runs on text already known to be ASCII, where `\s`, `\w` and `\b` agree with
//! JavaScript's.

use std::sync::LazyLock;

use crate::js;

const PYTHON_MODULES: &[&str] = &[
    "json", "re", "sys", "math", "collections", "itertools", "functools", "datetime", "time", "csv", "string",
    "textwrap", "statistics", "pathlib", "typing", "dataclasses", "enum", "hashlib", "base64", "random", "decimal",
    "fractions", "heapq", "bisect", "copy", "pprint", "io", "glob", "fnmatch", "difflib", "unicodedata", "zlib",
    "struct", "shutil", "argparse", "os",
];
/// Modules that may be imported whole but never through `from`.
const WHOLE_IMPORT_ONLY: [&str; 3] = ["os", "sys", "shutil"];
const OS_SAFE: &str = "path|getcwd|listdir|environ|getenv|sep|linesep|walk|scandir|stat|name|cpu_count|getpid|makedirs|mkdir|remove|unlink|rename|replace|rmdir|curdir|pardir|fspath";
const SYS_SAFE: &str = "argv|stdout|stderr|stdin|exit|version|version_info|platform|maxsize|path|byteorder|float_info|getsizeof";
const DENIED_IMPORTS: &[&str] = &[
    "os", "sys", "modules", "subprocess", "pty", "ctypes", "importlib", "runpy", "code", "codeop", "pdb", "builtins",
    "posix", "nt", "signal", "socket", "asyncio", "multiprocessing", "threading", "platform", "shlex", "cmd", "pickle",
    "marshal", "shelve", "webbrowser", "timeit", "trace", "imp", "sysconfig", "site", "select", "selectors", "mmap",
    "fcntl", "resource", "pwd", "grp", "termios", "tty", "pkgutil", "zipimport", "inspect", "types",
];
const NODE_MODULES: &[&str] = &[
    "fs", "path", "util", "os", "url", "crypto", "assert", "readline", "zlib", "buffer", "string_decoder", "events",
    "stream", "querystring", "perf_hooks", "fs/promises", "path/posix", "path/win32",
];

fn pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

fn fancy(source: &str) -> fancy_regex::Regex {
    fancy_regex::RegexBuilder::new(source)
        .backtrack_limit(100_000_000)
        .build()
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A match that gives up counts as a hit, so the body stays unproven.
fn hits(re: &fancy_regex::Regex, text: &str) -> bool {
    re.is_match(text).unwrap_or(true)
}

const NAME: &str = r"[A-Za-z_]\w*";

fn list_of(item: &str) -> String {
    let aliased = format!(r"{item}(?:[ \t]+as[ \t]+{NAME})?");
    format!(r"{aliased}(?:[ \t]*,[ \t]*{aliased})*")
}

fn module() -> String {
    format!(r"{NAME}(?:\.{NAME})*")
}

static PYTHON_IMPORT_LINE: LazyLock<regex::Regex> =
    LazyLock::new(|| pattern(&format!(r"^[ \t]*import[ \t]+({})[ \t]*$", list_of(&module()))));
static PYTHON_FROM_LINE: LazyLock<regex::Regex> =
    LazyLock::new(|| pattern(&format!(r"^[ \t]*from[ \t]+({})[ \t]+import[ \t]+({})[ \t]*$", module(), list_of(NAME))));
static PYTHON_NAMES: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy(r"\b(?:getattr|setattr|delattr|vars|globals|locals|eval|exec|compile|breakpoint|attrgetter|methodcaller|help|currentframe|_getframe|get_field|get_value|vformat|get_type_hints|get_annotations|ForwardRef|evaluate|eval_type|_eval_type|TypeAliasType)\b|\._|\b__(?!(?:name|main|file|doc|version)__)\w+__|\b(?:gi|cr|ag|tb|f|co)_\w+")
});
static PYTHON_ATTRIBUTES: LazyLock<regex::Regex> = LazyLock::new(|| {
    let denied: Vec<&str> =
        DENIED_IMPORTS.iter().copied().filter(|n| !["os", "sys", "platform"].contains(n)).collect();
    pattern(&format!(
        r"\.\s*(?:os|sys)\b|\b(?:system|popen|exec\w*|spawn\w*|posix_spawn\w*|startfile|fork\w*|modules|{})\b",
        denied.join("|")
    ))
});
static OS_USE: LazyLock<fancy_regex::Regex> = LazyLock::new(|| fancy(&format!(r"\bos\b(?!\.(?:{OS_SAFE})\b)")));
static SYS_USE: LazyLock<fancy_regex::Regex> = LazyLock::new(|| fancy(&format!(r"\bsys\b(?!\.(?:{SYS_SAFE})\b)")));
static OS_SAFE_NAME: LazyLock<regex::Regex> = LazyLock::new(|| pattern(&format!("^(?:{OS_SAFE})$")));
static SYS_SAFE_NAME: LazyLock<regex::Regex> = LazyLock::new(|| pattern(&format!("^(?:{SYS_SAFE})$")));
static ALIAS: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"[ \t]+as[ \t]+"));
static SAFE_ESCAPE: LazyLock<regex::Regex> =
    LazyLock::new(|| pattern(r#"\\[ntr\\'"/.dDsSwWbB()\[\]{}*+?^$|\-]"#));
static NODE_NAMES: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy(r"\b(?:eval|Function|constructor|prototype|__proto__|globalThis|global|this|arguments|Reflect|Proxy|mainModule|binding|dlopen|child_process|exec|execSync|spawn|getPrototypeOf|setPrototypeOf|getOwnPropertyDescriptors?|getOwnPropertyNames|getOwnPropertySymbols|defineProperty|defineProperties|__defineGetter__|__defineSetter__|__lookupGetter__|__lookupSetter__)\b|\._\w|\bimport\s*\(|\bprocess\b(?!\.(?:argv|env|cwd|stdout|stderr|stdin|exit|exitCode|platform|version|versions|hrtime|nextTick|memoryUsage|uptime|pid|arch|title)\b)")
});
static NODE_REQUIRE_CALL: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| fancy(r#"\brequire\s*\(\s*(['"])([^'"`\\$]*)\1\s*\)"#));
static REQUIRE_WORD: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\brequire\b"));
static NODE_IMPORT_LINE: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy(r#"^[ \t]*import[ \t]+(?:[\w*${},\t ]+[ \t]+from[ \t]+)?(['"])([^'"`\\$]*)\1[ \t]*;?[ \t]*$"#)
});
static IMPORT_WORD: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\bimport\b"));

fn literal_list() -> String {
    let literal = r#"(?:-?\d+(?:\.\d+)?|'[\w .:/-]*'|"[\w .:/-]*")"#;
    format!(r"{literal}(?:\s*,\s*{literal})*\s*,?")
}

static NODE_KEY: LazyLock<regex::Regex> = LazyLock::new(|| pattern(&format!(r"^\s*(?:{})?\s*$", literal_list())));
static PYTHON_KEY: LazyLock<regex::Regex> = LazyLock::new(|| {
    let slice = r"-?\d*\s*:\s*-?\d*(?:\s*:\s*-?\d*)?";
    pattern(&format!(r"^\s*(?:{}|{slice})?\s*$", literal_list()))
});
static INNERMOST_BRACKET: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r"\[([^\[\]]*)\]"));

fn root(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

/// Each item of an import list as its name and alias.
fn imported_names(list: &str) -> impl Iterator<Item = (&str, &str)> + Clone {
    list.split(',').map(|item| {
        let item = js::trim(item);
        match ALIAS.find(item) {
            Some(found) => (&item[..found.start()], &item[found.end()..]),
            None => (item, ""),
        }
    })
}

fn python_statement(line: &str) -> bool {
    if let Some(plain) = PYTHON_IMPORT_LINE.captures(line) {
        return imported_names(plain.get(1).map_or("", |m| m.as_str())).all(|(module, alias)| {
            let root = root(module);
            PYTHON_MODULES.contains(&root) && !((root == "os" || root == "sys") && !alias.is_empty())
        });
    }
    let Some(from) = PYTHON_FROM_LINE.captures(line) else { return false };
    let module = from.get(1).map_or("", |m| m.as_str());
    let list = from.get(2).map_or("", |m| m.as_str());
    let mut names = imported_names(list).map(|(name, _)| name);
    if names.clone().any(|name| DENIED_IMPORTS.contains(&name) || name.starts_with('_')) {
        return false;
    }
    match module {
        "os" => names.all(|name| OS_SAFE_NAME.is_match(name)),
        "sys" => names.all(|name| SYS_SAFE_NAME.is_match(name)),
        _ => {
            let root = root(module);
            PYTHON_MODULES.contains(&root) && !WHOLE_IMPORT_ONLY.contains(&root)
        }
    }
}

fn has_unsafe_escape(code: &str) -> bool {
    SAFE_ESCAPE.replace_all(code, "").contains('\\')
}

fn unreadable(code: &str) -> bool {
    !code.is_ascii() || code.contains("\\\n") || code.contains("\\\r\n") || has_unsafe_escape(code)
}

/// The lines split as `split(/\r?\n/)` does.
fn lines(code: &str) -> Vec<&str> {
    let mut out: Vec<&str> = code.split('\n').collect();
    let last = out.len() - 1;
    for line in &mut out[..last] {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    out
}

fn without_imports(lines: &[&str]) -> String {
    lines.iter().copied().filter(|l| !IMPORT_WORD.is_match(l)).collect::<Vec<_>>().join("\n")
}

/// True when every bracket pair, innermost first, holds only number or plain-string literals.
fn brackets_safe(code: &str, key: &regex::Regex) -> bool {
    let mut text = code.to_string();
    for _ in 0..=code.len() {
        let Some(found) = INNERMOST_BRACKET.captures(&text) else { return !text.contains(['[', ']']) };
        let (whole, inner) = match (found.get(0), found.get(1)) {
            (Some(whole), Some(inner)) => (whole.range(), inner.as_str()),
            _ => return false,
        };
        if !key.is_match(inner) {
            return false;
        }
        text.replace_range(whole, " 0 ");
    }
    false
}

fn python_inert(code: &str) -> bool {
    if unreadable(code) {
        return false;
    }
    let lines = lines(code);
    if !lines.iter().filter(|l| IMPORT_WORD.is_match(l)).all(|l| python_statement(l)) {
        return false;
    }
    let rest = without_imports(&lines);
    !hits(&PYTHON_NAMES, code)
        && !PYTHON_ATTRIBUTES.is_match(&rest)
        && !hits(&OS_USE, &rest)
        && !hits(&SYS_USE, &rest)
        && brackets_safe(code, &PYTHON_KEY)
}

fn node_module(specifier: &str) -> bool {
    NODE_MODULES.contains(&specifier.strip_prefix("node:").unwrap_or(specifier))
}

fn node_imports_safe(code: &str) -> bool {
    let lines = lines(code);
    let allowed = |line: &str| {
        matches!(NODE_IMPORT_LINE.captures(line), Ok(Some(m)) if node_module(m.get(2).map_or("", |g| g.as_str())))
    };
    if !lines.iter().filter(|l| IMPORT_WORD.is_match(l)).all(|l| allowed(l)) {
        return false;
    }
    let rest = without_imports(&lines);
    let mut required = 0;
    for found in NODE_REQUIRE_CALL.captures_iter(&rest) {
        let Ok(found) = found else { return false };
        if !node_module(found.get(2).map_or("", |g| g.as_str())) {
            return false;
        }
        required += 1;
    }
    REQUIRE_WORD.find_iter(&rest).count() == required
}

fn node_inert(code: &str) -> bool {
    !unreadable(code) && !hits(&NODE_NAMES, code) && brackets_safe(code, &NODE_KEY) && node_imports_safe(code)
}

/// `kind` is `python`, `node` or `any` (both rule sets, for text of unknown language).
pub fn proven_inert(code: &str, kind: &str) -> bool {
    match kind {
        "python" => python_inert(code),
        "node" => node_inert(code),
        _ => python_inert(code) && node_inert(code),
    }
}
