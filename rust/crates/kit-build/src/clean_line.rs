//! Whether a cargo command line is a clean, and the folders that clean deletes.
//!
//! Only the forms listed here are read. A line in another form that is a clean, or may become one, is refused with the plain
//! spelling, so a form cargo takes and this file does not know costs a retype and deletes nothing. The aliases and the folders
//! are cargo's own answers.

use kit_base::runner::{run_program, Program};
use kit_base::Env;
use serde_json::Value;

pub const CLEAN: &str = "clean";
/// How a clean is written so that it is read here.
pub const PLAIN: &str = "cargo [+toolchain] clean [-p <package>] [--release] [--target-dir <folder>] [--config <key=value>], run in the folder of the workspace";
/// Cargo runs these itself whatever a project's alias of the same name says.
const BUILT_IN: [&str; 23] = [
    "bench", "build", "check", "doc", "fetch", "fix", "generate-lockfile", "help", "init", "install", "metadata", "new", "package", "publish",
    "run", "rustc", "rustdoc", "search", "test", "tree", "uninstall", "update", "version",
];
const CONFIG: &str = "--config";
const TARGET_DIR: &str = "--target-dir";
const TARGET_DIR_ENV: &str = "CARGO_TARGET_DIR";
const MANIFEST: &str = "--manifest-path";
/// Options any cargo command takes, alone and with a value.
const ALONE: [&str; 5] = ["--verbose", "--quiet", "--offline", "--locked", "--frozen"];
const VALUED: [&str; 2] = [CONFIG, "--color"];
/// Those of a clean.
const CLEAN_ALONE: [&str; 4] = ["--release", "-r", "--doc", "--workspace"];
const CLEAN_VALUED: [&str; 6] = ["-p", "--package", "--profile", "--target", TARGET_DIR, MANIFEST];
const DELETES_NOTHING: [&str; 4] = ["--dry-run", "-n", "--help", "-h"];
/// Ahead of a command: options that only tell, and those whose value is known to be one word.
const TELLS: [&str; 5] = ["--version", "-V", "--list", "--help", "-h"];
const ONE_WORD: [&str; 3] = ["-C", "-Z", "--explain"];
/// How cargo ends its answer when no alias is set.
const NOT_SET: &str = "config value `alias` is not set";
const LIMIT_MS: u64 = 20_000;

pub type Read<T> = Result<T, String>;

/// What a clean deletes.
#[derive(Debug)]
pub struct Folders {
    /// The target folder, and the build folder where cargo's settings part the two.
    pub deleted: Vec<String>,
    pub workspace: String,
    /// The command line or `CARGO_TARGET_DIR` names the only folder there is.
    pub is_named: bool,
}

/// One cargo and where it runs.
pub struct Cargo<'a> {
    pub program: &'a str,
    pub cwd: &'a str,
    pub env: &'a Env,
}

fn is_alone(word: &str) -> bool {
    let is_short = |letters: &str| !letters.is_empty() && letters.bytes().all(|letter| letter == b'v' || letter == b'q');
    ALONE.contains(&word) || word.strip_prefix('-').is_some_and(is_short)
}

/// Whether `word` is one of `options` with its value behind a `=`.
fn is_joined(word: &str, options: &[&str]) -> bool {
    word.split_once('=').is_some_and(|(name, value)| name.starts_with("--") && options.contains(&name) && !value.is_empty())
}

/// Every place where the command of a line may stand, and the words ahead of it that are not plainly read. Behind an option
/// nobody knows here the next word is taken for its value and for none.
fn commands(line: &[String], takes_toolchain: bool) -> (Vec<usize>, Vec<&str>) {
    let (mut found, mut unread, mut seen, mut next) = (Vec::new(), Vec::new(), vec![false; line.len()], vec![0]);
    while let Some(at) = next.pop() {
        let Some(word) = line.get(at).map(String::as_str).filter(|_| !std::mem::replace(&mut seen[at], true)) else { continue };
        if is_alone(word) || is_joined(word, &VALUED) || (at == 0 && takes_toolchain && word.starts_with('+')) {
            next.push(at + 1);
        } else if VALUED.contains(&word) {
            next.push(at + 2);
        } else if !word.starts_with(['-', '+']) {
            found.push(at);
        } else {
            unread.push(word);
            if ONE_WORD.contains(&word) {
                next.push(at + 2);
            } else if TELLS.contains(&word) || word.starts_with("-C") || word.starts_with("-Z") {
                next.push(at + 1);
            } else {
                next.extend([at + 1, at + 2]);
            }
        }
    }
    (found, unread)
}

/// Whether a clean with these options deletes; an error names the first word that is not read here.
fn deletes(options: &[String]) -> Read<bool> {
    let mut deletes = true;
    let mut rest = options.iter().map(String::as_str);
    while let Some(word) = rest.next() {
        let takes_value = VALUED.contains(&word) || CLEAN_VALUED.contains(&word);
        let is_read = if takes_value {
            rest.next().is_some_and(|value| !value.is_empty() && !value.starts_with('-'))
        } else {
            is_alone(word) || CLEAN_ALONE.contains(&word) || DELETES_NOTHING.contains(&word) || is_joined(word, &VALUED) || is_joined(word, &CLEAN_VALUED)
        };
        if !is_read {
            return Err(format!("`{word}` is not read here on a clean"));
        }
        deletes &= !DELETES_NOTHING.contains(&word);
    }
    Ok(deletes)
}

fn toolchain(line: &[String]) -> Option<&str> {
    line.first().map(String::as_str).filter(|word| word.starts_with('+'))
}

/// The toolchain and the `--config` words of a line that is plainly read.
fn settings(line: &[String]) -> Vec<&str> {
    let mut found: Vec<&str> = toolchain(line).into_iter().collect();
    for (at, word) in line.iter().enumerate() {
        if word == CONFIG {
            found.extend(line[at..].iter().take(2).map(String::as_str));
        } else if is_joined(word, &[CONFIG]) {
            found.push(word);
        }
    }
    found
}

/// The value of an option written `--name value` or `--name=value`.
fn value<'a>(line: &'a [String], name: &str) -> Option<&'a str> {
    line.iter().enumerate().find_map(|(at, word)| if word == name { line.get(at + 1).map(String::as_str) } else { word.strip_prefix(name)?.strip_prefix('=') })
}

/// The words of an alias, as cargo splits them.
fn words(alias: &Value) -> Option<Vec<String>> {
    match alias {
        Value::String(line) => Some(line.split_whitespace().map(str::to_string).collect()),
        Value::Array(words) => words.iter().map(|word| word.as_str().map(str::to_string)).collect(),
        _ => None,
    }
}

impl Cargo<'_> {
    fn ask(&self, args: &[&str], env: &Env) -> Read<Value> {
        let mut env = env.clone();
        env.set("CARGO_TERM_COLOR", "never");
        // A question never fetches a toolchain.
        env.set("RUSTUP_AUTO_INSTALL", "0");
        let ran = run_program(&Program { program: self.program, args, cwd: self.cwd, env: &env, stdin: None, limit_ms: Some(LIMIT_MS) });
        if ran.succeeded() {
            return serde_json::from_slice(&ran.stdout).map_err(|error| format!("cargo's answer cannot be read: {error}"));
        }
        let said = String::from_utf8_lossy(&ran.stderr);
        let mut lines = said.lines().map(str::trim).filter(|line| !line.is_empty());
        let first = lines.clone().next();
        Err(lines.find(|line| line.starts_with("error")).or(first).map_or_else(|| format!("cargo gave no answer ({:?})", ran.ending), str::to_string))
    }

    /// The aliases of the config files. Cargo expands aliases before it reads `--config`, so those say nothing here.
    fn aliases(&self, line: &[String]) -> Read<Value> {
        let mut env = self.env.clone();
        // `cargo config` answers a stable cargo only so.
        env.set("RUSTC_BOOTSTRAP", "1");
        let asked: Vec<&str> = toolchain(line).into_iter().chain(["-Z", "unstable-options", "config", "get", "alias", "--format", "json"]).collect();
        match self.ask(&asked, &env) {
            Err(why) if why.contains(NOT_SET) => Ok(Value::Null),
            answer => answer.map(|mut read| read["alias"].take()),
        }
    }

    /// The words that alias `name` stands for; an environment variable goes before the files.
    fn alias(&self, name: &str, files: &Value) -> Read<Option<Vec<String>>> {
        if !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
            return Err(format!("`{name}` is no plain name of a command"));
        }
        let file = files.get(name);
        let unread = || format!("the alias `{name}` is not one line of words");
        match self.env.get(&format!("CARGO_ALIAS_{}", name.replace('-', "_").to_uppercase())) {
            Some(_) if file.is_some_and(|alias| !alias.is_string()) => Err(unread()),
            Some(line) => Ok(words(&line.into())),
            None => file.map(|alias| words(alias).ok_or_else(unread)).transpose(),
        }
    }

    /// The command line with its alias written out when it is a clean that deletes, `None` when it is none. An error tells why a
    /// line that is a clean or may become one is not read.
    pub fn clean(&self, args: &[String]) -> Read<Option<Vec<String>>> {
        let mut line = args.to_vec();
        let mut files = None;
        let mut seen: Vec<String> = Vec::new();
        // Where the words of the last alias stand.
        let mut own = 0..0;
        loop {
            let (found, unread) = commands(&line, seen.is_empty());
            if let Some(alias) = seen.last().filter(|_| found.is_empty() || found.iter().any(|at| !own.contains(at))) {
                return Err(format!("the alias `{alias}` names no command"));
            }
            if found.iter().any(|at| line[*at] == CLEAN) {
                if let Some(word) = unread.first() {
                    return Err(format!("`{word}` is not read here on a clean"));
                }
                let at = found[0];
                if let Some(alias) = seen.last() {
                    if seen.len() > 1 || at != own.start || line[own].iter().any(|word| word.starts_with(CONFIG)) {
                        return Err(format!("the alias `{alias}` is more than a plain clean"));
                    }
                }
                return Ok(deletes(&line[at + 1..])?.then_some(line));
            }
            if found.iter().all(|at| BUILT_IN.contains(&line[*at].as_str())) {
                return Ok(None);
            }
            // A `-Z` changes no alias; anything else may name another folder, whose aliases nobody asked for.
            if let Some(word) = unread.iter().find(|word| found.len() > 1 || !word.starts_with("-Z")) {
                return Err(format!("`{word}` is not read here ahead of a command"));
            }
            let at = found[0];
            let name = line[at].clone();
            if seen.contains(&name) {
                return Err(format!("the alias `{name}` stands for itself"));
            }
            if files.is_none() {
                files = Some(self.aliases(args)?);
            }
            let Some(words) = self.alias(&name, files.as_ref().unwrap_or(&Value::Null))? else { return Ok(None) };
            own = at..at + words.len();
            line.splice(at..=at, words);
            seen.push(name);
        }
    }

    /// The folders that `line`, a clean as [`Cargo::clean`] gives it, deletes.
    pub fn folders(&self, line: &[String]) -> Read<Folders> {
        let mut env = self.env.clone();
        // The option and the variable go before every config, and are taken from the same folder.
        if let Some(dir) = value(line, TARGET_DIR) {
            env.set(TARGET_DIR_ENV, dir);
        }
        let mut asked = settings(line);
        asked.extend(["metadata", "--no-deps", "--offline", "--format-version", "1"]);
        if let Some(manifest) = value(line, MANIFEST) {
            asked.extend([MANIFEST, manifest]);
        }
        let read = self.ask(&asked, &env)?;
        let folder = |key: &str| read[key].as_str().filter(|path| !path.is_empty());
        let (Some(target), Some(workspace)) = (folder("target_directory"), folder("workspace_root")) else {
            return Err("cargo names no target folder".to_string());
        };
        let build = folder("build_directory").filter(|build| *build != target);
        Ok(Folders {
            deleted: [Some(target), build].into_iter().flatten().map(str::to_string).collect(),
            workspace: workspace.to_string(),
            is_named: build.is_none() && env.non_empty(TARGET_DIR_ENV).is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    /// The answer with no cargo there to ask.
    fn unasked(text: &str) -> Read<Option<Vec<String>>> {
        Cargo { program: "no-such-program", cwd: "D:/", env: &Env::from_pairs([("", "")]) }.clean(&line(text))
    }

    #[test]
    fn an_everyday_command_asks_cargo_nothing() {
        let plain = ["build", "+nightly test -p clean", "--config a=1 check", "-vq run -- clean", "clean --dry-run", "clean -p x -n", "clean --help", "--version", "--list", "--explain E0308", "help clean"];
        let odd = ["-Zbuild-std build --target x", "-C dir test -p x", "-Cdir check", "+nightly -Z x doc", "--help build"];
        for text in plain.into_iter().chain(odd) {
            assert_eq!(unasked(text), Ok(None), "{text}");
        }
    }

    #[test]
    fn a_clean_is_read_in_its_plain_forms_and_in_no_other() {
        for text in ["clean", "+nightly -q --offline clean -p help -r", "--config a=1 clean --config=b=2 --target-dir version", "clean --profile dev --manifest-path=x --color never"] {
            assert_eq!(unasked(text), Ok(Some(line(text))), "{text}");
        }
        for text in ["-C a clean", "-Ca clean", "-qC a clean", "-qC build clean", "-vZfoo clean", "-Z a clean", "-- clean", "--new x clean", "clean -Zfoo", "clean -pgame", "clean -qr", "clean x", "clean --", "clean --target", "clean -p -r", "clean --package= a"] {
            assert!(unasked(text).is_err_and(|why| why.contains("is not read here")), "{text}");
        }
        for text in ["a.b", "-C a wipe", "-qC build wipe", "--new x wipe", "wipe"] {
            assert!(unasked(text).is_err(), "{text}");
        }
    }
}
