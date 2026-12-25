//! The edition a file's crate declares (hooks/lib/rust-lint.mjs), `edition.workspace = true` followed to the
//! workspace's `[workspace.package]`.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;

const DEFAULT_EDITION: &str = "2021";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static HEADER: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*\[([^\]]+)\]\s*$"));
static LITERAL: LazyLock<Regex> = LazyLock::new(|| rx(r#"^\s*edition\s*=\s*"([0-9]{4})""#));
static INHERITED: LazyLock<Regex> = LazyLock::new(|| rx(r"^\s*edition\s*(\.\s*workspace\s*=\s*true|=\s*\{\s*workspace\s*=\s*true\s*\})"));

enum Found {
    Edition(String),
    FromWorkspace,
}

fn edition_in(text: &str, section: &str) -> Option<Found> {
    let mut current = String::new();
    for line in text.lines() {
        if let Some(header) = HEADER.captures(line) {
            current = header[1].trim().to_string();
        } else if current == section {
            if let Some(literal) = LITERAL.captures(line) {
                return Some(Found::Edition(literal[1].to_string()));
            }
            if INHERITED.is_match(line) {
                return Some(Found::FromWorkspace);
            }
        }
    }
    None
}

pub fn rust_edition(file: &str) -> String {
    let style = Style::native();
    let mut section = "package";
    let mut dir = jspath::dirname(style, file);
    loop {
        if let Ok(bytes) = std::fs::read(jspath::join(style, &[&dir, "Cargo.toml"])) {
            match edition_in(&String::from_utf8_lossy(&bytes), section) {
                Some(Found::Edition(edition)) => return edition,
                Some(Found::FromWorkspace) => section = "workspace.package",
                None => {}
            }
        }
        let parent = jspath::dirname(style, &dir);
        if parent == dir {
            return DEFAULT_EDITION.to_string();
        }
        dir = parent;
    }
}
