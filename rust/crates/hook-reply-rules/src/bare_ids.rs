//! Ticket, decision and run ids in a reply to the maintainer (hooks/lib/bare-ids.mjs).

use crate::js::{fancy, pattern};
use crate::prose_ask::own_voice;

/// So many ids on a line, with at most this many words for each, is a pasted list.
const LIST_RUN: usize = 3;
const LIST_WORDS_PER_ID: usize = 2;

const TICKET_ID: &str = r"\b(?!(?:UTF|SHA|ISO|MD|AES|RSA|CRC)-\d)[A-Z]{2,5}-[A-Z]?\d{1,5}\b";
const RUN_ID: &str = r"\brun-\d{4}[\w-]*";
const SHA: &str = r"\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}\b";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BareIds {
    pub ids: Vec<String>,
    /// The first line that is a list of id-like tokens.
    pub pasted_list: Option<String>,
}

impl BareIds {
    pub fn flagged(&self) -> bool {
        !self.ids.is_empty() || self.pasted_list.is_some()
    }
}

static NAMED: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| fancy(&format!("{TICKET_ID}|{RUN_ID}")));
static ANY: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| fancy(&format!("{TICKET_ID}|{RUN_ID}|{SHA}")));

fn found<'a>(re: &fancy_regex::Regex, line: &'a str) -> Vec<&'a str> {
    re.find_iter(line).filter_map(Result::ok).map(|m| m.as_str()).collect()
}

/// Read over the reply's own voice; a landing-receipt commit line never counts.
pub fn bare_id_report(text: &str) -> BareIds {
    let own = own_voice(text);
    let commit_line = pattern!(r"(?i)^\s*[0-9a-f]{7,40}\s.*\|.*\|");
    let lines: Vec<&str> = own.split('\n').filter(|l| !commit_line.is_match(l)).collect();
    let ids = lines.iter().flat_map(|l| found(&NAMED, l)).map(str::to_string).collect();
    let pasted_list = lines.iter().find_map(|line| {
        let ids = found(&ANY, line).len();
        if ids < LIST_RUN {
            return None;
        }
        let rest = ANY.replace_all(line, " ");
        let words = pattern!(r"[A-Za-z][A-Za-z'’-]*").find_iter(&rest).count();
        (words <= ids * LIST_WORDS_PER_ID).then(|| kit_base::jstext::trim(line).to_string())
    });
    BareIds { ids, pasted_list }
}
