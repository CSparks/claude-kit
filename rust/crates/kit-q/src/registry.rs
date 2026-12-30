//! `--registry <crate-version>`: a search of one dependency crate's source, in the cargo registry or a `vendor` folder of the
//! repo (scripts/q-registry.mjs). A crate is small, so its files are read and no index is kept.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::local_files;
use regex::Regex;

use crate::ctx::{dirname, exists, join, relative, Ctx};
use crate::index::source::{describe, File};
use crate::Stop;

const SKIPPED: [&str; 3] = ["target", ".git", "node_modules"];
const VENDOR_DEPTH: usize = 4;
const VENDOR: &str = "vendor";
const FLAG: &str = "--registry";

static SPEC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)-([0-9]+\.[0-9]+\.[0-9]+.*)$").expect("a pattern of this crate compiles"));
static LOCKED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\[\[package\]\]\s*name = "([^"]+)"\s*version = "([^"]+)""#).expect("a pattern of this crate compiles"));
static MANIFEST_VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^version\s*=\s*"([^"]+)""#).expect("a pattern of this crate compiles"));

/// One copy of a crate on disk.
struct Copy {
    version: Option<String>,
    dir: String,
    place: &'static str,
}

/// Splits `--registry <spec>` out of the arguments; `None` when it is not there.
pub fn take(args: &[String]) -> (Option<String>, Vec<String>) {
    let mut rest = Vec::new();
    let mut spec = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == FLAG {
            spec = Some(args.next().cloned().unwrap_or_default());
        } else if let Some(value) = arg.strip_prefix(FLAG).and_then(|rest| rest.strip_prefix('=')) {
            spec = Some(value.to_string());
        } else {
            rest.push(arg.clone());
        }
    }
    (spec, rest)
}

fn folders(dir: &str) -> Vec<String> {
    let Ok(entries) = local_files::entries(dir) else { return Vec::new() };
    entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

fn registry_dir(ctx: &Ctx) -> String {
    let home = ctx.env.non_empty("CARGO_HOME").map_or_else(|| join(&[&ctx.env.home_dir(), ".cargo"]), str::to_string);
    join(&[&home, "registry", "src"])
}

fn vendor_dirs(dir: &str, depth: usize, found: &mut Vec<String>) {
    for name in folders(dir) {
        let child = join(&[dir, &name]);
        if name == VENDOR {
            found.push(child);
        } else if depth < VENDOR_DEPTH && !SKIPPED.contains(&name.as_str()) && !name.starts_with('.') {
            vendor_dirs(&child, depth + 1, found);
        }
    }
}

fn manifest_version(dir: &str) -> Option<String> {
    let text = local_files::read(&join(&[dir, "Cargo.toml"])).ok()?;
    MANIFEST_VERSION.captures(&String::from_utf8_lossy(&text)).map(|found| found[1].to_string())
}

fn copies(ctx: &Ctx, name: &str, root: &str) -> Vec<Copy> {
    let version_of = |folder: &str| SPEC.captures(folder).filter(|found| &found[1] == name).map(|found| found[2].to_string());
    let registry = registry_dir(ctx);
    let mut vendored = Vec::new();
    vendor_dirs(root, 1, &mut vendored);
    let sources = folders(&registry).into_iter().map(|source| (join(&[&registry, &source]), "registry"));
    let mut found = Vec::new();
    for (parent, place) in sources.chain(vendored.into_iter().map(|dir| (dir, "vendor"))) {
        for folder in folders(&parent) {
            let dir = join(&[&parent, &folder]);
            if place == "vendor" && folder == name {
                found.push(Copy { version: manifest_version(&dir), dir, place });
            } else if let Some(version) = version_of(&folder) {
                found.push(Copy { version: Some(version), dir, place });
            }
        }
    }
    found
}

/// The versions of `name` in the nearest Cargo.lock, from the caller's folder up to the repo.
fn locked_versions(ctx: &Ctx, name: &str, root: &str) -> Vec<String> {
    let top = ctx.resolve(root);
    let mut dir = if relative(&top, &ctx.cwd).starts_with("..") { top.clone() } else { ctx.resolve(".") };
    loop {
        let lock = join(&[&dir, "Cargo.lock"]);
        if exists(&lock) {
            let text = local_files::read(&lock).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let mut versions: Vec<String> = Vec::new();
            for found in LOCKED.captures_iter(&text).filter(|found| &found[1] == name) {
                if !versions.contains(&found[2].to_string()) {
                    versions.push(found[2].to_string());
                }
            }
            return versions;
        }
        let parent = dirname(&dir);
        if dir == top || parent == dir {
            return Vec::new();
        }
        dir = parent;
    }
}

fn listed(name: &str, copies: &[Copy]) -> String {
    let line = |copy: &Copy| format!("{name}-{} ({}: {})", copy.version.as_deref().unwrap_or("?"), copy.place, jspath::slashed(&copy.dir));
    copies.iter().map(line).collect::<Vec<_>>().join("\n  ")
}

/// The version a bare crate name stands for: the one the lock file pins, else the one copy on disk.
fn version_for(ctx: &Ctx, spec: &str, name: &str, copies: &[Copy], root: &str) -> Result<Option<String>, Stop> {
    let mut locked = locked_versions(ctx, name, root);
    if locked.len() > 1 {
        let names: Vec<String> = locked.iter().map(|version| format!("{name}-{version}")).collect();
        let text = format!("'{spec}' is locked at {} versions: {}. Name one: --registry {name}-<version>", locked.len(), names.join(", "));
        return Err(Stop::Message(text));
    }
    match (locked.pop(), copies) {
        (Some(version), _) => Ok(Some(version)),
        (None, [copy]) => Ok(copy.version.clone()),
        (None, []) => {
            let place = jspath::slashed(&registry_dir(ctx));
            Err(Stop::Message(format!("no crate '{spec}' in the cargo registry ({place}) or a vendor dir under {}.", jspath::slashed(root))))
        }
        (None, _) => {
            let (count, all) = (copies.len(), listed(name, copies));
            Err(Stop::Message(format!("'{spec}' matches {count} copies on disk; name one with --registry {name}-<version>:\n  {all}")))
        }
    }
}

/// The source folder of the crate `spec` names; the error lists the candidates when it does not pick one.
pub fn crate_dir(ctx: &Ctx, spec: &str, root: &str) -> Result<String, Stop> {
    let parts = SPEC.captures(spec);
    let name = parts.as_ref().map_or(spec, |parts| parts.get(1).map_or(spec, |name| name.as_str()));
    let copies = copies(ctx, name, root);
    let version = match &parts {
        Some(parts) => Some(parts[2].to_string()),
        None => version_for(ctx, spec, name, &copies, root)?,
    };
    if let Some(copy) = copies.iter().find(|copy| copy.version == version) {
        return Ok(copy.dir.clone());
    }
    let present = match copies.is_empty() {
        true => "No copy of that crate is present; run cargo fetch.".to_string(),
        false => format!("Present:\n  {}", listed(name, &copies)),
    };
    Err(Stop::Message(format!("{name}-{} is not on disk (cargo registry or a vendor dir). {present}", version.as_deref().unwrap_or("null"))))
}

/// The files of a crate that an index would hold.
pub fn crate_files(dir: &str) -> Vec<File> {
    fn visit(dir: &str, rel: &str, out: &mut Vec<File>) {
        let Ok(entries) = local_files::entries(&join(&[dir, rel])) else { return };
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue };
            let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
                visit(dir, &child, out);
            } else if kind.is_file() {
                out.extend(describe(dir, &child));
            }
        }
    }
    let mut out = Vec::new();
    visit(&jspath::normalize(Style::native(), dir), "", &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crate_is_taken_out_of_the_arguments() {
        let args = |line: &str| line.split(' ').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(take(&args("x --registry a-1.2.3 y")), (Some("a-1.2.3".into()), args("x y")));
        assert_eq!(take(&args("x --registry=a")), (Some("a".into()), args("x")));
        assert_eq!(take(&args("x --registry")), (Some(String::new()), args("x")));
        assert_eq!(take(&args("x")), (None, args("x")));
    }
}
