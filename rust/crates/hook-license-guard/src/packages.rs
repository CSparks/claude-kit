//! The package names an install command adds. The line is split as the shell splits it, so only the words of the install
//! itself are read. Where a part of it is not read for certain, [`hidden`] says so. NOT COVERED: a name a variable
//! or a substitution holds or completes, and a PowerShell line whose quoting is in doubt, with all below it.

use std::sync::LazyLock;

use kit_shell::command_lead::{command_name, command_word_index, WalkOptions};
use kit_shell::deeper_commands::{self, Named};
use kit_shell::shell_lexer::{words, LexOptions};
use kit_shell::shell_segments::readings;
use regex::Regex;

/// A package manager: the words that add a package, and the options whose value is the next word.
struct Manager {
    name: &'static str,
    adds: &'static [&'static str],
    takes_value: &'static [&'static str],
}

const NPM: &[Manager] = &[
    Manager {
        name: "npm",
        adds: &["install", "i", "add"],
        takes_value: &["--prefix", "-C", "-w", "--workspace", "--registry", "--tag", "--omit", "--include", "--cache", "--loglevel"],
    },
    Manager { name: "yarn", adds: &["add"], takes_value: &["--registry", "--cwd", "--cache-folder", "--modules-folder"] },
    Manager {
        name: "pnpm",
        adds: &["add", "install", "i"],
        takes_value: &["--filter", "-F", "--dir", "-C", "--prefix", "--store-dir", "--reporter", "--registry"],
    },
];
const CARGO: &[Manager] = &[Manager {
    name: "cargo",
    adds: &["add"],
    takes_value: &[
        "--features", "-F", "-p", "--package", "--manifest-path", "--rename", "--path", "--git", "--branch", "--tag", "--rev", "--registry",
        "--target", "--config", "--color",
    ],
}];

static SCOPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(@[^/]+/[^@]+)").expect("a fixed pattern"));

/// The words an add command of one of `managers` names, options and their values left out.
fn added(command: &str, shell: &str, managers: &[Manager]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in readings(command, shell).parts() {
        let tokens = words(&part.text, LexOptions::shell(shell));
        let values: Vec<&str> = tokens.iter().filter(|t| !t.redirect && t.raw != "{").map(|t| t.value.as_str()).collect();
        let Some(at) = command_word_index(&values, &WalkOptions::default()) else { continue };
        let name = command_name(values[at]);
        let Some(manager) = managers.iter().find(|m| name.eq_ignore_ascii_case(m.name)) else { continue };
        let mut args = values[at + 1..].iter();
        let mut operands = Vec::new();
        while let Some(word) = args.next() {
            if manager.takes_value.contains(word) {
                args.next();
            } else if !word.starts_with(['-', '+']) {
                operands.push(*word);
            }
        }
        if operands.first().is_some_and(|verb| manager.adds.contains(verb)) {
            let named = operands[1..].iter().filter(|word| !word.starts_with(['.', '/']) && !word.contains("://"));
            for word in named {
                // Two readings of the line may both hold the command.
                if !found.iter().any(|known| known == word) {
                    found.push(word.to_string());
                }
            }
        }
    }
    found
}

/// Why a command that adds a package may stand in the line where commands are not read.
pub fn hidden(command: &str, shell: &str) -> Option<&'static str> {
    let wanted: Vec<Named> = NPM.iter().chain(CARGO).map(|manager| (manager.name, manager.adds)).collect();
    deeper_commands::hidden(command, shell, &wanted)
}

/// What `npm install`, `npm i`, `npm add`, `yarn add`, `pnpm add`, `pnpm install` and `pnpm i` name, each with the
/// version asked for. An alias is named by its target.
pub fn npm_packages(command: &str, shell: &str) -> Vec<String> {
    // `<alias>@npm:<target>` installs the target, whatever it is called.
    added(command, shell, NPM).iter().filter_map(|word| spec(word.rsplit("npm:").next().unwrap_or(word))).collect()
}

/// What `cargo add` names, each with the version asked for.
pub fn cargo_packages(command: &str, shell: &str) -> Vec<String> {
    added(command, shell, CARGO).iter().filter_map(|word| spec(word)).collect()
}

/// `foo@1.2.3` or `@scope/pkg`; `None` for a word that names no package.
fn spec(word: &str) -> Option<String> {
    let (name, _) = split_spec(word);
    (!name.is_empty()).then(|| word.to_string())
}

/// A spec as its name and the version asked for, empty when none is.
pub(crate) fn split_spec(spec: &str) -> (&str, &str) {
    let name = if spec.starts_with('@') {
        SCOPED.find(spec).map_or("", |found| found.as_str())
    } else {
        spec.split('@').next().unwrap_or("")
    };
    let rest = &spec[name.len()..];
    (name, rest.strip_prefix('@').unwrap_or(""))
}
