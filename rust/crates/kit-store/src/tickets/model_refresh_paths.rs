//! Where the weekly capability reassessment may write (hooks/lib/model-refresh-paths.mjs).

pub const REFRESH_PREFIXES: &[&str] = &["research/", ".ai/decisions/"];
pub const REFRESH_FILES: &[&str] = &[".ai/config.yml", ".ai/model-lineup.json"];

pub fn refresh_path_allowed(path: &str) -> bool {
    !path.split('/').any(|part| part == "..")
        && (REFRESH_PREFIXES.iter().any(|prefix| path.starts_with(prefix)) || REFRESH_FILES.contains(&path))
}

/// The paste-ready `[paths:]` tag.
pub fn refresh_paths_tag() -> String {
    let all: Vec<&str> = REFRESH_PREFIXES.iter().chain(REFRESH_FILES).copied().collect();
    format!("[paths: {}]", all.join(", "))
}
