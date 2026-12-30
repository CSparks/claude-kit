//! The words a project allows for its items, from `.ai/config.yml` (scripts/t-config.mjs). Read line by line, so a file no
//! YAML reader takes still counts.

use std::collections::HashMap;
use std::fs;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::js::DOT;
use regex::Regex;

use crate::pattern::pattern;

/// The routes that end on the ticket board.
const BOARD: [&str; 2] = ["tickets", "backlog"];

#[derive(Debug)]
pub struct Config {
    pub flow: Vec<String>,
    pub human_only: Vec<String>,
    pub off_board: Vec<String>,
    pub uat: String,
    pub archive: String,
    pub classifications: Vec<String>,
    /// The classifications that make a ticket.
    pub ticket_types: Vec<String>,
    pub routes: HashMap<String, String>,
    pub type_priority: HashMap<String, String>,
    pub priorities: Vec<String>,
}

fn texts(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_string()).collect()
}

impl Default for Config {
    fn default() -> Config {
        Config {
            flow: texts(&["todo", "doing", "review", "done"]),
            human_only: Vec::new(),
            off_board: texts(&["superseded"]),
            uat: "required".to_string(),
            archive: "tickets/archive".to_string(),
            classifications: Vec::new(),
            ticket_types: Vec::new(),
            routes: HashMap::new(),
            type_priority: HashMap::new(),
            priorities: texts(&["critical", "high", "medium", "low"]),
        }
    }
}

fn unquoted(text: &str) -> &str {
    let text = trim(text);
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

fn list(found: Option<regex::Captures>, or: Vec<String>) -> Vec<String> {
    found.map_or(or, |found| found[1].split(',').map(unquoted).filter(|word| !word.is_empty()).map(str::to_string).collect())
}

static UAT: LazyLock<Regex> = LazyLock::new(|| kit_store::js::regex(&format!(r"(?m)^uat:[ \t]*\n(?:[ \t]+{DOT}*\n)*?[ \t]+default:[ \t]*(\w+)")));

static GATE: LazyLock<Regex> = LazyLock::new(|| kit_store::js::regex(&format!(r"(?m)^provenance:[ \t]*\n(?:[ \t]+{DOT}*\n)*?[ \t]+gate:[ \t]*(\w+)")));

fn text_of(ai: &str) -> Option<String> {
    let bytes = fs::read(jspath::join(Style::native(), &[ai, "config.yml"])).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Whether the project refuses to start work that points at nothing it came from.
pub fn blocks_without_trail(ai: &str) -> bool {
    text_of(ai).is_some_and(|text| GATE.captures(&text).is_some_and(|found| &found[1] == "block"))
}

pub fn read(ai: &str) -> Config {
    let or = Config::default();
    let Some(text) = text_of(ai) else { return or };
    let mut config = Config {
        flow: list(pattern!(r"(?m)^\s*flow:\s*\[([^\]]*)\]").captures(&text), or.flow),
        human_only: list(pattern!(r"(?m)^\s*human_only:\s*\[([^\]]*)\]").captures(&text), or.human_only),
        off_board: list(pattern!(r"(?m)^\s*off_board:\s*\[([^\]]*)\]").captures(&text), or.off_board),
        priorities: list(pattern!(r"(?m)^priorities:\s*\[([^\]]*)\]").captures(&text), or.priorities),
        uat: UAT.captures(&text).map_or(or.uat, |found| found[1].to_string()),
        archive: pattern!(r"archive_done_to:[ \t]*(\S+)").captures(&text).map_or(or.archive, |found| found[1].to_string()),
        ..Config::default()
    };
    let block = text.split('\n').skip_while(|line| !pattern!(r"^classifications:\s*$").is_match(line)).skip(1);
    for line in block.take_while(|line| !pattern!(r"^\S").is_match(line)) {
        let Some(name) = pattern!(r"^\s{2}([A-Za-z][\w-]*):").captures(line).map(|found| found[1].to_string()) else { continue };
        let route = pattern!(r"routes_to:[ \t]*([A-Za-z-]+)").captures(line).map(|found| found[1].to_string());
        if let Some(priority) = pattern!(r"priority:[ \t]*([A-Za-z-]+)").captures(line) {
            config.type_priority.insert(name.clone(), priority[1].to_string());
        }
        if route.as_deref().is_none_or(|route| BOARD.contains(&route)) {
            config.ticket_types.push(name.clone());
        }
        config.routes.extend(route.map(|route| (name.clone(), route)));
        config.classifications.push(name);
    }
    config
}
