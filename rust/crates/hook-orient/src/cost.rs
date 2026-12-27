//! What a new session carries before the first prompt (`contextLine`, scripts/context-budget.mjs): the orientation
//! plus the files the harness inlines, about four characters a token.

use hook_core::Call;
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::{cache_dir, mtime_ms, path_key, stat_cached, FileStat};
use serde_json::Value;

const WARN_TOKENS: usize = 20_000;
const FAIL_TOKENS: usize = 25_000;
const CHARS_PER_TOKEN: usize = 4;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

pub fn tokens(text: &str) -> usize {
    text.encode_utf16().count().div_ceil(CHARS_PER_TOKEN)
}

fn read(file: &str) -> String {
    std::fs::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

fn description(text: &str) -> &str {
    text.split('\n').find_map(|line| line.strip_prefix("description:")).map_or("", |rest| rest.trim_start().trim_end_matches('\r'))
}

/// One line per skill and agent: its file name and description. Each description is kept by file version, so a session
/// start stats the files and opens one.
fn listings(call: &Call) -> String {
    let kit = call.kit_root.as_str();
    let mut sources = Vec::new();
    for folder in ["skills", "agents"] {
        let Ok(entries) = std::fs::read_dir(join(&[kit, folder])) else { continue };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for name in names {
            let file = if folder == "skills" { join(&[kit, folder, &name, "SKILL.md"]) } else { join(&[kit, folder, &name]) };
            if !file.ends_with(".md") {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(&file) {
                sources.push(FileStat { path: file, name, mtime_ms: mtime_ms(&meta), size: meta.len() });
            }
        }
    }
    let cache = format!("listings-{}", path_key(kit));
    let described = stat_cached(&cache_dir(&call.env, kit), &cache, &sources, |file| description(&read(file)).into());
    let line = |(source, value): (&FileStat, &Value)| format!("{}: {}", source.name, value.as_str().unwrap_or_default());
    sources.iter().zip(&described).map(line).collect::<Vec<_>>().join("\n")
}

/// The tokens of the inlined files.
fn files(call: &Call, root: &str) -> usize {
    let home = call.env.home_dir();
    let encoded = jspath::resolve(Style::native(), &call.cwd, &[root]).replace([':', '\\', '/', ' '], "-");
    let of = |parts: &[&str]| tokens(&read(&join(parts)));
    of(&[&home, ".claude", "CLAUDE.md"])
        + of(&[root, "CLAUDE.md"])
        + of(&[root, "CLAUDE.local.md"])
        + of(&[&home, ".claude", "projects", &encoded, "memory", "MEMORY.md"])
        + tokens(&listings(call))
}

pub fn line(call: &Call, root: &str, orientation: &str) -> String {
    let orient = tokens(orientation);
    let files = files(call, root);
    let total = orient + files;
    let (mark, how) = if total > WARN_TOKENS { ("!! ", " — node scripts/context-budget.mjs") } else { ("", "") };
    format!("{mark}context: orient {orient} + files {files} = {total} tokens of {FAIL_TOKENS} ceiling (warn {WARN_TOKENS}){how}")
}
