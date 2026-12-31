//! Bound explicit libtest parallelism without changing a custom harness's command line.
use kit_broker::slots::cargo_metadata_read::{read_metadata, workspace_args};
use kit_broker::slots::cargo_scope_dirs::{roots, selection};

use crate::command::Judged;
use crate::run::Build;

const FLAG: &str = "--test-threads";

pub fn requested(judged: &Judged, args: &[String]) -> bool {
    matches!(judged.named.as_str(), "test" | "bench")
        && args
            .iter()
            .skip_while(|s| *s != "--")
            .skip(1)
            .take_while(|s| *s != "--")
            .any(|s| s == FLAG || s.starts_with("--test-threads="))
}

fn selected(args: &[String], kind: &str, name: Option<&str>) -> bool {
    use kit_broker::slots::cargo_targets::Targets;
    // A broad selector or a wildcard might include the custom binary.
    let Some(targets) = Targets::selected_by(args) else { return true };
    let names = match kind {
        "lib" => return targets.lib,
        "test" => targets.tests,
        "bin" => targets.bins,
        "example" => targets.examples,
        "bench" => targets.benches,
        _ => return true,
    };
    names.iter().any(|wanted| name.is_none_or(|n| n == wanted) || wanted.contains(['*', '?', '[']))
}

fn standard(manifest: &str, args: &[String]) -> bool {
    let Ok(table) = manifest.parse::<toml::Table>() else { return false };
    for kind in ["lib", "test", "bin", "example", "bench"] {
        let Some(value) = table.get(kind) else { continue };
        let targets = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
        for target in targets {
            if target.get("harness").and_then(toml::Value::as_bool) == Some(false) && selected(args, kind, target.get("name").and_then(toml::Value::as_str)) {
                return false;
            }
        }
    }
    true
}

pub fn limit(build: &Build, args: &mut [String], cores: i64) {
    if !requested(build.judged, args) {
        return;
    }
    let Some(end) = args.iter().position(|arg| arg == "--") else { return };
    let (own, rest) = args.split_at_mut(end);
    // The shared package parser does not resolve the compact -pNAME form.
    if own.iter().any(|arg| arg.starts_with("-p") && arg != "-p" && !arg.starts_with("-p=")) {
        return;
    }
    let doc = read_metadata(build.args, build.cwd, build.cargo, build.env);
    let Ok(meta) = doc.as_ref() else { return };
    let at = workspace_args(own, build.cwd);
    let cwd = std::path::Path::new(&at.manifest).parent().and_then(|p| p.to_str()).unwrap_or(&at.cwd);
    let (packages, _) = roots(meta, &selection(own), cwd);
    // One argument vector reaches all selected targets. Leave ambiguous or mixed runs alone.
    if packages.is_empty()
        || !packages.iter().all(|pkg| {
            pkg["manifest_path"]
                .as_str()
                .and_then(|path| kit_base::local_files::read_text(path).ok())
                .is_some_and(|text| standard(&text, own))
        })
    {
        return;
    }
    clamp(&mut rest[1..], cores);
}

fn clamp(rest: &mut [String], cores: i64) {
    let mut split = false;
    let mut reported = false;
    for arg in rest.iter_mut().take_while(|s| *s != "--") {
        let value = if split { Some(arg.as_str()) } else { arg.strip_prefix("--test-threads=") };
        if let Some(value) = value {
            if value.parse::<u64>().is_ok_and(|n| n > cores as u64) {
                if !reported {
                    eprintln!("[build-budget] test threads reduced from {value} to {cores} to fit the grant");
                    reported = true;
                }
                *arg = if split { cores.to_string() } else { format!("{FLAG}={cores}") };
            }
        }
        split = arg == FLAG;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_libtest_counts_are_changed() {
        let words = |s: &str| s.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        for line in ["run -- --test-threads=20", "nextest run -- --test-threads=20", "test --no-run"] {
            let args = words(line);
            let judged = crate::command::judge("cargo", &args, "D:/no-such-folder");
            assert!(!requested(&judged, &args));
        }
        let mut args = words("--test-threads=9999999999 --ignored -j 12 -- --test-threads=9");
        clamp(&mut args, 3);
        assert_eq!(args, words("--test-threads=3 --ignored -j 12 -- --test-threads=9"));
        let invalid = words("--test-threads=0 --test-threads=abc --test-threads");
        let mut args = invalid.clone();
        clamp(&mut args, 3);
        assert_eq!(args, invalid);
        let mixed = "[[test]]\nname='manual'\nharness=false\n";
        assert!(!standard(mixed, &words("test --tests")));
        assert!(!standard(mixed, &words("test --test=m*")));
        assert!(standard(mixed, &words("test --lib")));
    }
}
