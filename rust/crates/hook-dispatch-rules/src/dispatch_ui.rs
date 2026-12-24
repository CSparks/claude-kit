//! The `ui-framework-first` check of the dispatch gate (hooks/dispatch-ui.mjs).

use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_store::dispatch::dispatch_broker::declared_paths;
use kit_store::frameworks::dispatch_readonly::read_only_dispatch;
use kit_store::tickets::gate_tokens::UI_FRAMEWORK_CHECKED;
use regex::Regex;

use crate::context::Dispatch;
use crate::js::{re, regex};

pub const UI_CHECK: &str = "ui-framework-first";
const SIZING_UI: [&str; 6] = ["font[- ]size", "val::px", "ppu", "margin", "padding", "safe area"];
const SIZING_LOOSE: [&str; 6] = ["px", "pixels?", "gap", "anchor", "scale", "resolution"];
const SIZING_LAYOUT: [&str; 1] = ["layout"];
const NEAR_WORDS: usize = 8;

/// The sizing words that count in `text`: a floor plan or a renderer gives some of them another meaning.
fn sizing_words(text: &str) -> Regex {
    let layout_vocab = re!(r"(?i)\b(?:procedural(?:ly)?|dungeons?|rooms?|levels?|world[- ]?gen(?:eration)?|tilemaps?|floor ?plans?|chunks?)\b");
    let render_vocab = re!(r"(?i)\b(?:shaders?|wgsl|glsl|sky|skybox|clouds?|raymarch(?:ing|ed)?|fragment|vertex|rg-graphics|renderer|rendering|gpu|volumetric|atmosphere|lighting|textures?|meshes|mesh)\b");
    let renders = render_vocab.is_match(text);
    let mut kept: Vec<&str> = SIZING_UI.to_vec();
    if !renders {
        kept.extend(SIZING_LOOSE);
    }
    if !renders && !layout_vocab.is_match(text) {
        kept.extend(SIZING_LAYOUT);
    }
    regex(&format!(r"(?i)\b(?:{})\b", kept.join("|")))
}

/// The first UI noun and sizing word that sit in one clause.
fn near_each_other(text: &str, noun: &Regex, sizing: &Regex) -> Option<(String, String)> {
    for n in noun.find_iter(text) {
        for s in sizing.find_iter(text) {
            let span = &text[n.start().min(s.start())..n.start().max(s.start())];
            if re!(r"\s+").split(span).count() <= NEAR_WORDS + 1 && !re!(r"[.;!?\n]\s").is_match(span) {
                return Some((n.as_str().to_string(), s.as_str().to_string()));
            }
        }
    }
    None
}

/// `(noun, sizing)` that make a brief UI work; `strict_only` keeps unmistakable UI words.
pub fn ui_match(prompt: &str, strict_only: bool) -> Option<(String, String)> {
    let text = re!(r"(?i)\S*(?:[_/\\]|\.[a-z]{1,5}\b)\S*").replace_all(prompt, " ");
    if strict_only {
        let noun = re!(r"(?i)\b(?:hud|ui|menus?|widgets?|buttons?|labels?)\b");
        let sizing = regex(&format!(r"(?i)\b(?:{}|text fit(?:ting)?|fit-text)\b", SIZING_UI.join("|")));
        return near_each_other(&text, noun, &sizing);
    }
    near_each_other(&text, re!(r"(?i)\b(?:hud|ui|menu|menus|screen|screens|panel|widget|overlay)\b"), &sizing_words(&text))
}

pub fn ui_work(prompt: &str) -> bool {
    ui_match(prompt, false).is_some()
}

fn paths_outside_ui(prompt: &str, root: &str) -> bool {
    let segment = re!(r"(?i)^(?:rg-ui[\w-]*|[\w-]*-ui|ui|hud|menus?|screens?)$");
    declared_paths(prompt, root).is_some_and(|paths| paths.iter().all(|p| p != "*" && !p.split('/').any(|s| segment.is_match(s))))
}

pub fn ui_block(call: &Dispatch, footer: &str) -> Option<String> {
    let kind = call.agent_type();
    if re!(r"(?i)(?:^|:)rg-ui-engineer$").is_match(kind) || UI_FRAMEWORK_CHECKED.is_in(call.prompt) {
        return None;
    }
    // A patch-worker writes through the broker, so it builds UI although its own Write tool is confined.
    if !re!(r"(?i)(?:^|:)patch-worker$").is_match(kind) && read_only_dispatch(&call.definitions(), call.root, kind, call.prompt) {
        return None;
    }
    if !Path::new(&jspath::join(Style::native(), &[call.root, "rapid-game"])).exists() {
        return None;
    }
    let asset_writer = re!(r"(?i)(?:^|:)(?:game-asset-artist|rg-townplan|rg-props[\w-]*|props[\w-]*)$").is_match(kind);
    let (noun, sizing) = ui_match(call.prompt, asset_writer && paths_outside_ui(call.prompt, call.root))?;
    Some(
        [
            "BLOCKED: this brief sizes or lays out UI, and the rapid-game framework owns that.".to_string(),
            format!("  agent: {}", if kind.is_empty() { "(default)" } else { kind }),
            format!("  matched: \"{noun}\" with \"{sizing}\" in one clause (a UI noun and a sizing word)"),
            String::new(),
            "UI mechanisms (frames, tokens, fit-text, nav, lint) live in rg-ui / rg-ui-bevy, with proportional defaults:".to_string(),
            "a game states intent, never pixels. Read rapid-game/docs/CRATES.md and UI_MANIFESTO.md before building any of it in the game.".to_string(),
            String::new(),
            "Fix: dispatch claude-kit:rg-ui-engineer (it builds the mechanism in the framework), or add".to_string(),
            "[ui-framework-checked: <the rg-ui mechanism this reuses, or why none applies>] to the prompt.".to_string(),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    )
}
