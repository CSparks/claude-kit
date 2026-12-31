//! Whether a cargo command line is a clean, and the folders that clean deletes. Cargo itself is asked for both, with the
//! settings of the command line, so nothing is judged that cargo would not use.

use kit_base::runner::{run_program, Program};
use kit_base::Env;
use serde_json::Value;

use crate::command::subcommand_at;

pub const CLEAN: &str = "clean";
const DRY_RUN: [&str; 2] = ["--dry-run", "-n"];
const TELLS_ONLY: [&str; 4] = ["--help", "-h", "--version", "-V"];
/// Cargo runs these itself whatever a project's alias of the same name says.
const BUILT_IN: [&str; 21] = [
    "bench", "build", "check", "doc", "fetch", "fix", "generate-lockfile", "init", "install", "metadata", "new", "package", "publish", "run",
    "rustc", "rustdoc", "search", "test", "tree", "uninstall", "update",
];
const CONFIG: &str = "--config";
const TARGET_DIR: &str = "--target-dir";
const TARGET_DIR_ENV: &str = "CARGO_TARGET_DIR";
const MANIFEST: &str = "--manifest-path";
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

/// The words ahead of a bare `--`.
fn own(args: &[String]) -> &[String] {
    &args[..args.iter().position(|arg| arg == "--").unwrap_or(args.len())]
}

/// The toolchain, folder, `-Z` and, where `configs`, `--config` words of a command line, as written.
fn settings(args: &[String], configs: bool) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = own(args).iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        let is_config = arg.starts_with(CONFIG);
        if is_config && !configs {
            if arg == CONFIG {
                rest.next();
            }
        } else if [CONFIG, "-Z", "-C"].contains(&arg) {
            found.push(arg);
            found.extend(rest.next());
        } else if arg.starts_with(['+']) || ["--config=", "-Z", "-C"].iter().any(|start| arg.starts_with(start)) {
            found.push(arg);
        }
    }
    found
}

/// The value of an option written `--name value` or `--name=value`.
fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let own = own(args);
    let after = |at: usize| own.get(at + 1).map_or("", String::as_str);
    own.iter().enumerate().find_map(|(at, arg)| if arg == name { Some(after(at)) } else { arg.strip_prefix(name)?.strip_prefix('=') })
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
    fn aliases(&self, args: &[String]) -> Read<Value> {
        let mut env = self.env.clone();
        // `cargo config` answers a stable cargo only so.
        env.set("RUSTC_BOOTSTRAP", "1");
        let asked = [settings(args, false).as_slice(), &["-Z", "unstable-options", "config", "get", "alias", "--format", "json"]].concat();
        match self.ask(&asked, &env) {
            Err(why) if why.contains(NOT_SET) => Ok(Value::Null),
            answer => answer.map(|mut read| read["alias"].take()),
        }
    }

    /// The words that alias `name` stands for; an environment variable goes before the files.
    fn alias(&self, name: &str, files: &Value) -> Read<Option<Vec<String>>> {
        let variable = format!("CARGO_ALIAS_{}", name.replace(['-', '.'], "_").to_uppercase());
        if let Some(line) = self.env.get(&variable) {
            return Ok(words(&line.into()));
        }
        let Some(alias) = files.get(name) else { return Ok(None) };
        words(alias).map(Some).ok_or_else(|| format!("the alias `{name}` is no list of words"))
    }

    /// The command line with its aliases written out when it is a clean that deletes, `None` when it is none.
    pub fn clean(&self, args: &[String]) -> Read<Option<Vec<String>>> {
        let mut line = args.to_vec();
        let mut files = None;
        let mut seen: Vec<String> = Vec::new();
        while let Some(at) = subcommand_at(&line) {
            let name = line[at].clone();
            if name == CLEAN {
                let deletes = !own(&line).iter().any(|arg| DRY_RUN.contains(&arg.as_str()) || TELLS_ONLY.contains(&arg.as_str()));
                return Ok(deletes.then_some(line));
            }
            if BUILT_IN.contains(&name.as_str()) {
                return Ok(None);
            }
            if seen.contains(&name) {
                return Err(format!("the alias `{name}` stands for itself"));
            }
            if files.is_none() {
                files = Some(self.aliases(&line[..at])?);
            }
            let Some(words) = self.alias(&name, files.as_ref().unwrap_or(&Value::Null))? else { return Ok(None) };
            line.splice(at..=at, words);
            seen.push(name);
        }
        Ok(None)
    }

    /// The folders that `line`, a clean as [`Cargo::clean`] gives it, deletes.
    pub fn folders(&self, line: &[String]) -> Read<Folders> {
        let mut env = self.env.clone();
        let named = value(line, TARGET_DIR);
        // The option and the variable go before every config, and are taken from the same folder.
        if let Some(dir) = named {
            env.set(TARGET_DIR_ENV, dir);
        }
        let mut asked = settings(line, true);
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

    #[test]
    fn the_settings_of_a_line_are_found_in_every_spelling() {
        let args = line("+nightly -C a --config b=1 -Zx clean --config=c=2 --target-dir d -Z y -- --config e=3");
        assert_eq!(settings(&args, true), ["+nightly", "-C", "a", "--config", "b=1", "-Zx", "--config=c=2", "-Z", "y"]);
        assert_eq!(settings(&args, false), ["+nightly", "-C", "a", "-Zx", "-Z", "y"]);
        assert_eq!((value(&args, TARGET_DIR), value(&line("clean --target-dir=t"), TARGET_DIR), value(&args, MANIFEST)), (Some("d"), Some("t"), None));
    }

    #[test]
    fn an_everyday_command_asks_cargo_nothing() {
        let env = Env::from_pairs([("", "")]);
        let cargo = Cargo { program: "no-such-program", cwd: "D:/", env: &env };
        for args in ["build", "test -p clean", "--config a=1 check", "clean --dry-run", "clean -p x -n", "clean --help", "--version"] {
            assert_eq!(cargo.clean(&line(args)), Ok(None), "{args}");
        }
        for args in ["clean", "-q clean -p help", "clean --target-dir version"] {
            assert_eq!(cargo.clean(&line(args)), Ok(Some(line(args))), "{args}");
        }
        assert!(cargo.clean(&line("wipe")).is_err());
    }
}
