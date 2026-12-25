//! The warning that `~/.claude/CLAUDE.md` was built from sources that have since changed (scripts/composed-claude.mjs).

use hook_core::Call;
use kit_base::jspath::{self, Style};
use sha2::{Digest, Sha256};

const OVERLAY_SEPARATOR: &str = "\n<!-- overlay -->\n";
const STAMP_HEAD: &str = "<!-- source-hash: ";
const STAMP_TAIL: &str = " -->";
const HASH_CHARS: usize = 64;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn read(file: &str) -> Option<String> {
    std::fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

pub fn source_hash(base: &str, overlay: &str) -> String {
    let digest = Sha256::digest(format!("{base}{OVERLAY_SEPARATOR}{overlay}").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn stamp(composed: &str) -> Option<&str> {
    composed.split('\n').find_map(|line| {
        let hash = line.strip_suffix('\r').unwrap_or(line).strip_prefix(STAMP_HEAD)?.strip_suffix(STAMP_TAIL)?;
        (hash.len() == HASH_CHARS && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(hash)
    })
}

pub fn warning(call: &Call) -> Option<String> {
    let env = &call.env;
    let claude = env.non_empty("CLAUDE_HOME").map_or_else(|| join(&[&env.home_dir(), ".claude"]), str::to_string);
    let base = read(&join(&[&call.kit_root, "user-config", "CLAUDE.global.md"]))?;
    let file = join(&[&claude, "CLAUDE.md"]);
    let composed = read(&file)?;
    let private = env.non_empty("CLAUDE_KIT_PRIVATE").map_or_else(|| join(&[&claude, "private"]), str::to_string);
    let expected = source_hash(&base, &read(&join(&[&private, "CLAUDE.md"])).unwrap_or_default());
    let state = match stamp(&composed) {
        None => "unstamped",
        Some(found) if found != expected => "stale",
        Some(_) => return None,
    };
    let bootstrap = join(&[&call.kit_root, "bootstrap.mjs"]);
    Some(format!(
        "!! GLOBAL INSTRUCTIONS OUT OF DATE ({state}): {file} was built from older sources, so rules added since do not load. Run `node \"{bootstrap}\"`, then restart the session."
    ))
}
