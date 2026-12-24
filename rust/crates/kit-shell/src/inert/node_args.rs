//! What `node [options] <script|-e code> ...` runs, read from node's option grammar.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;

const HARMLESS_VALUE_OPTIONS: [&str; 5] = ["-C", "--conditions", "--input-type", "--title", "--stack-trace-limit"];
const BUILTIN_REPORTERS: [&str; 5] = ["dot", "junit", "lcov", "spec", "tap"];
const CHECK_SHORT: &str = "-c";
const TEST_FLAG: &str = "--test";
const STDIN: &str = "-";
const END_OF_OPTIONS: &str = "--";

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static CODE_LOADING_LONG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^--(?:require|import|loader|experimental-loader|env-file|env-file-if-exists)(?:=|$)"));
static CODE_LOADING_SHORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]*r"));
static INLINE_LONG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--(?:eval|print)(?:=|$)"));
static COMBINED_SHORT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-[A-Za-z]+$"));
/// The flags that take no value and load no code, in exactly these spellings.
const HARMLESS_FLAGS: [&str; 18] = [
    "--check", "--no-warnings", "--no-deprecation", "--trace-warnings", "--trace-deprecation", "--trace-uncaught",
    "--enable-source-maps", "--harmony", "--expose-gc", "--preserve-symlinks", "--abort-on-uncaught-exception",
    "--pending-deprecation", "--no-experimental-fetch", "--test-only", "--test-force-exit",
    "--experimental-strip-types", "--experimental-vm-modules", "--experimental-test-coverage",
];
/// The test-runner options whose value is data, taken attached or from the next word.
const TEST_VALUE_OPTIONS: [&str; 5] =
    ["--test-name-pattern", "--test-skip-pattern", "--test-concurrency", "--test-timeout", "--test-shard"];
static SELF_CONTAINED_LONG: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^--(?:conditions|input-type|title|stack-trace-limit|max-old-space-size|max-http-header-size)=")
});
static TEST_SCRIPT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[tT][eE][sS][tT]\.(?:[mM]?[jJ][sS]|[cC][jJ][sS])$"));
static ANY_EXTENSION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[A-Za-z0-9]+$"));

fn base_name(word: &str) -> String {
    let name = js::drop_path(word);
    let cut = name.len().checked_sub(4).filter(|&at| {
        name.as_bytes()[at..].eq_ignore_ascii_case(b".exe")
    });
    cut.map_or_else(|| name.to_string(), |at| name[..at].to_string())
}

/// True when the argument carries inline code: `-e`, `-p`, `--eval[=]`, `--print[=]`, or combined short flags with `e`
/// or `p`.
pub fn is_node_inline_flag(arg: &str) -> bool {
    INLINE_LONG.is_match(arg) || (COMBINED_SHORT.is_match(arg) && arg.contains(['e', 'p']))
}

/// Node reads an underscore in a long option's name as a dash.
fn loads_code(arg: &str) -> bool {
    if !arg.starts_with("--") {
        return CODE_LOADING_SHORT.is_match(arg);
    }
    let name_end = arg.find('=').unwrap_or(arg.len());
    CODE_LOADING_LONG.is_match(&format!("{}{}", arg[..name_end].replace('_', "-"), &arg[name_end..]))
}

fn attached_value(arg: &str) -> &str {
    if !arg.starts_with("--") {
        return arg.find('r').map_or(arg, |at| &arg[at + 1..]);
    }
    arg.find('=').map_or("", |at| &arg[at + 1..])
}

/// For a test-runner option that names a module: the values that load none.
fn runner_module_builtins(arg: &str) -> Option<&'static [&'static str]> {
    if !arg.starts_with("--") {
        return None;
    }
    match arg.split('=').next().unwrap_or(arg).replace('_', "-").as_str() {
        "--test-reporter" => Some(&BUILTIN_REPORTERS),
        "--test-global-setup" => Some(&[]),
        _ => None,
    }
}

/// The module or env file each code-loading option before the script names, in call order.
pub fn node_loaded_modules<S: AsRef<str>>(args: &[S]) -> Vec<String> {
    let mut loaded = Vec::new();
    let mut i = 0;
    // True after an option this cannot place: the next plain word may be its value, not the script.
    let mut may_take_value = false;
    while i < args.len() {
        let a = args[i].as_ref();
        if a == END_OF_OPTIONS || a == STDIN {
            break;
        }
        if !a.starts_with('-') {
            if !may_take_value {
                break;
            }
            may_take_value = false;
            i += 1;
            continue;
        }
        may_take_value = false;
        if HARMLESS_VALUE_OPTIONS.contains(&a) {
            i += 1;
        } else {
            let builtins = runner_module_builtins(a);
            if builtins.is_some() || loads_code(a) {
                let mut value = attached_value(a);
                if value.is_empty() {
                    i += 1;
                    value = args.get(i).map_or("", AsRef::as_ref);
                }
                if !value.is_empty() && !builtins.is_some_and(|names| names.contains(&value)) {
                    loaded.push(value.to_string());
                }
            } else {
                // Of node's short options only `-C`, `-r`, `-e` and `-p` take a value, each read elsewhere.
                may_take_value =
                    a.starts_with("--") && !(a.contains('=') || HARMLESS_FLAGS.contains(&a) || a == TEST_FLAG);
            }
        }
        i += 1;
    }
    loaded
}

/// The script word as written, empty when the call runs inline code or stdin, loads code before the script, or uses an
/// option this cannot place.
pub fn node_script_path<S: AsRef<str>>(args: &[S]) -> String {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_ref();
        if a == END_OF_OPTIONS {
            return args.get(i + 1).map_or_else(String::new, |s| s.as_ref().to_string());
        }
        if !a.starts_with('-') {
            return if loads_later(&args[i + 1..]) { String::new() } else { a.to_string() };
        }
        if a == STDIN || is_node_inline_flag(a) || loads_code(a) {
            return String::new();
        }
        if HARMLESS_VALUE_OPTIONS.contains(&a) {
            i += 1;
        } else if !(a == CHECK_SHORT || SELF_CONTAINED_LONG.is_match(a) || HARMLESS_FLAGS.contains(&a)) {
            return String::new();
        }
        i += 1;
    }
    String::new()
}

/// The script's file name, under the conditions of [`node_script_path`].
pub fn node_script_name<S: AsRef<str>>(args: &[S]) -> String {
    base_name(&node_script_path(args))
}

/// True when a test report goes to a file, which may be any file, a source file included.
fn writes_report_file<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().enumerate().any(|(i, arg)| {
        let arg = arg.as_ref();
        let (name, value) = arg.split_once('=').map_or((arg, None), |(n, v)| (n, Some(v)));
        name.replace('_', "-") == "--test-reporter-destination"
            && !matches!(value.or_else(|| args.get(i + 1).map(AsRef::as_ref)), Some("stdout" | "stderr"))
    })
}

/// How many further words a test run's option takes; `None` for an option not known to load no code.
fn harmless_test_option(arg: &str) -> Option<usize> {
    let (name, value) = arg.split_once('=').map_or((arg, None), |(n, v)| (n, Some(v)));
    if (value.is_none() && HARMLESS_FLAGS.contains(&name)) || SELF_CONTAINED_LONG.is_match(arg) {
        return Some(0);
    }
    // A reporter's name and destination are judged over the whole call.
    let takes_value = TEST_VALUE_OPTIONS.contains(&name) || name.starts_with("--test-reporter");
    takes_value.then(|| usize::from(value.is_none()))
}

/// True when any word of the call, before `--`, names code to load.
fn loads_later<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().map(AsRef::as_ref).enumerate().take_while(|&(_, a)| a != END_OF_OPTIONS).any(|(i, a)| {
        let next = args.get(i + 1).map_or("", AsRef::as_ref);
        let named = a.split_once('=').map_or(next, |(_, value)| value);
        loads_code(a) || runner_module_builtins(a).is_some_and(|builtins| !builtins.contains(&named))
    })
}

/// The test files a `node --test` or `node x.test.mjs` call runs; `None` for any other call.
pub fn node_test_files<S: AsRef<str>>(args: &[S]) -> Option<Vec<String>> {
    let mut runner = false;
    let mut at = 0;
    while at < args.len() {
        let a = args[at].as_ref();
        if a == END_OF_OPTIONS {
            at += 1;
            break;
        }
        if !a.starts_with('-') {
            break;
        }
        if a == TEST_FLAG {
            runner = true;
        } else {
            at += harmless_test_option(a)?;
        }
        at += 1;
    }
    if loads_later(args) || writes_report_file(args) {
        return None;
    }
    let rest = args.get(at..).unwrap_or_default().iter().map(|a| a.as_ref().to_string());
    let files: Vec<String> = if runner { rest.filter(|a| !a.starts_with('-')).collect() } else { rest.take(1).collect() };
    if !runner && files.len() != 1 {
        return None;
    }
    let is_test_path = |f: &String| TEST_SCRIPT.is_match(f) || (runner && !ANY_EXTENSION.is_match(f));
    files.iter().all(is_test_path).then_some(files)
}
