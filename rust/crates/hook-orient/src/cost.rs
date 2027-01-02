//! What a new session carries before the first prompt (`contextLine`, scripts/context-budget.mjs): the orientation
//! plus the files the harness inlines, about four characters a token.

use kit_background_facts::{Kind, Run};
use kit_base::jspath::{self, Style};
use kit_base::stat_cache::{cache_dir, mtime_ms, path_key, stat_cached, FileStat};
use kit_base::{local_files, Env};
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
    local_files::read(file).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default()
}

fn description(text: &str) -> &str {
    text.split('\n').find_map(|line| line.strip_prefix("description:")).map_or("", |rest| rest.trim_start().trim_end_matches('\r'))
}

/// One line per skill and agent: its file name and description. Each description is kept by file version, and a new copy of
/// the kit is all new files, so this runs off the start's path.
fn listings(env: &Env, kit: &str) -> String {
    let mut sources = Vec::new();
    for folder in ["skills", "agents"] {
        let Ok(entries) = local_files::entries(&join(&[kit, folder])) else { continue };
        let mut names: Vec<String> = entries.map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for name in names {
            let file = if folder == "skills" { join(&[kit, folder, &name, "SKILL.md"]) } else { join(&[kit, folder, &name]) };
            if !file.ends_with(".md") {
                continue;
            }
            if let Ok(meta) = local_files::metadata(&file) {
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

/// Lines of a transcript read while looking for its first answer.
const FIRST_ANSWER_WITHIN: usize = 400;

/// The input tokens of the first request a transcript records.
fn first_request(file: &str) -> Option<u64> {
    let lines = std::io::BufReader::new(local_files::open(file).ok()?);
    let usage = std::io::BufRead::lines(lines).take(FIRST_ANSWER_WITHIN).map_while(Result::ok).find_map(|line| {
        let entry: Value = serde_json::from_str(&line).ok()?;
        (entry.get("type")? == "assistant").then(|| entry.get("message")?.get("usage").cloned())?
    })?;
    let of = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    Some(of("input_tokens") + of("cache_creation_input_tokens") + of("cache_read_input_tokens")).filter(|total| *total > 0)
}

/// The whole first request of the project's newest other session, as the harness counted it.
fn whole(ctx: &Ctx) -> Option<u64> {
    let encoded = jspath::resolve(Style::native(), &ctx.call.cwd, &[&ctx.root]).replace([':', '\\', '/', ' '], "-");
    let folder = join(&[&ctx.call.env.home_dir(), ".claude", "projects", &encoded]);
    let own = ctx.call.payload.get("session_id").and_then(Value::as_str).unwrap_or("");
    let mut files: Vec<_> = local_files::entries(&folder)
        .ok()?
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "jsonl") && path.file_stem().is_some_and(|stem| stem != own))
        .filter_map(|path| {
            let path = path.to_string_lossy().into_owned();
            Some((local_files::metadata(&path).ok()?.modified().ok()?, path))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.iter().take(3).find_map(|(_, path)| first_request(path))
}

pub fn line(ctx: &Ctx, orientation: &str) -> String {
    let orient = tokens(orientation);
    let listed = listed(ctx);
    let files = files(ctx) + listed.unwrap_or(0);
    let total = orient + files;
    let (mark, how) = if total > WARN_TOKENS { ("!! ", " — node scripts/context-budget.mjs") } else { ("", "") };
    let without = if listed.is_some() { "" } else { ", the skill and agent list not counted yet" };
    let whole = whole(ctx).map_or_else(String::new, |tokens| format!("; whole first request of the last session {tokens}"));
    format!("{mark}context: orient {orient} + files {files} = {total} tokens of {FAIL_TOKENS} ceiling (warn {WARN_TOKENS}{without}){how}{whole}")
}
