//! What a new session carries before the first prompt (`contextLine`, scripts/context-budget.mjs): the orientation
//! plus the files the harness inlines, about four characters a token.

use kit_background_facts::{Kind, Run};
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::{cache_dir, mtime_ms, path_key, stat_cached, FileStat};
use kit_base::Env;
use serde_json::Value;

use crate::Ctx;

const LISTINGS: Kind = Kind { name: "orient-listings", stale_after_ms: 10 * 60_000, limit_ms: 30_000 };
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

/// One line per skill and agent: its file name and description. Each description is kept by file version, and a new copy of
/// the kit is all new files, so this runs off the start's path.
fn listings(env: &Env, kit: &str) -> String {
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
    let described = stat_cached(&cache_dir(env, kit), &cache, &sources, |file| description(&read(file)).into());
    let line = |(source, value): (&FileStat, &Value)| format!("{}: {}", source.name, value.as_str().unwrap_or_default());
    sources.iter().zip(&described).map(line).collect::<Vec<_>>().join("\n")
}

/// The tokens of the listing as last counted, `None` before the first count.
fn listed(ctx: &Ctx) -> Option<usize> {
    let kit = ctx.call.kit_root.clone();
    let count = move |run: &Run| Some(tokens(&listings(&run.env, &kit)).to_string());
    ctx.facts.ask(&LISTINGS, "", &ctx.call.env, ctx.call.clock.now_ms, count)?.value.parse().ok()
}

/// The tokens of the inlined files.
fn files(ctx: &Ctx) -> usize {
    let (root, home) = (ctx.root.as_str(), ctx.call.env.home_dir());
    let encoded = jspath::resolve(Style::native(), &ctx.call.cwd, &[root]).replace([':', '\\', '/', ' '], "-");
    let of = |parts: &[&str]| tokens(&read(&join(parts)));
    of(&[&home, ".claude", "CLAUDE.md"])
        + of(&[root, "CLAUDE.md"])
        + of(&[root, "CLAUDE.local.md"])
        + of(&[&home, ".claude", "projects", &encoded, "memory", "MEMORY.md"])
}

pub fn line(ctx: &Ctx, orientation: &str) -> String {
    let orient = tokens(orientation);
    let listed = listed(ctx);
    let files = files(ctx) + listed.unwrap_or(0);
    let total = orient + files;
    let (mark, how) = if total > WARN_TOKENS { ("!! ", " — node scripts/context-budget.mjs") } else { ("", "") };
    let without = if listed.is_some() { "" } else { ", the skill and agent list not counted yet" };
    format!("{mark}context: orient {orient} + files {files} = {total} tokens of {FAIL_TOKENS} ceiling (warn {WARN_TOKENS}{without}){how}")
}
