//! The signed work a session may not go idle on (hooks/lib/open-work.mjs): the loop rulings of `.ai/config.yml` that
//! are still in force.

use kit_base::ids::ID_CITE_SRC;
use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::dispatch::superseded_decisions::superseded_ids;
use kit_store::tickets::frontmatter::{field, frontmatter_block};

use crate::js::pattern;
use crate::stop_rules_config::loop_rulings;

/// True when his message tells the session to stop or pause.
pub fn told_to_stop(text: &str) -> bool {
    let said = jstext::trim(text);
    let told = pattern!(r"(?i)^\s*(?:ok(?:ay)?,?\s+)?(?:please\s+)?(?:stop|pause|halt)\b|\b(?:you can|please) (?:stop|pause)\b|\bstop (?:the loop|now|here)\b");
    let negated = pattern!(r"(?i)\b(?:don'?t|do not|never|not|no)\s+(?:\w+\s+)?(?:stop|pause|halt)");
    told.is_match(said) && !negated.is_match(said) && !pattern!(r"\?\s*$").is_match(said)
}

/// `(file name, text)` of every decision; none when one cannot be read.
fn decisions(root: &str) -> Vec<(String, String)> {
    let dir = jspath::join(Style::native(), &[root, ".ai", "decisions"]);
    let read = || -> std::io::Result<Vec<(String, String)>> {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if name.ends_with(".md") {
                let bytes = std::fs::read(jspath::join(Style::native(), &[&dir, &name]))?;
                found.push((name, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
        found.sort_by(|a, b| jstext::cmp_utf16(&a.0, &b.0));
        Ok(found)
    };
    read().unwrap_or_default()
}

/// What a decision file says of itself. A line about an amendment may stand above its frontmatter.
struct Ruling<'a> {
    id: String,
    /// The day, then the id's number: a later ruling is greater.
    made: (String, u64),
    says: [String; 2],
    text: &'a str,
}

impl<'a> Ruling<'a> {
    fn read(text: &'a str) -> Option<Ruling<'a>> {
        let start = pattern!(r"(?m)^---\r?$").find(text)?.start();
        let meta = frontmatter_block(&text[start..]);
        let (id, date) = (field(meta, "id"), field(meta, "date"));
        let number = id.rsplit_once("-D")?.1.parse().ok()?;
        (!date.is_empty()).then(|| Ruling { made: (date, number), says: ["title", "summary"].map(|key| field(meta, key)), id, text })
    }

    fn stops_the_loop(&self) -> bool {
        let stops = pattern!(r"(?i)\bloop (?:stops|ends|is stopped|is over)\b|\b(?:stop|end)s? the (?:[\w-]+ ){0,2}loop\b");
        let unless = pattern!(r"(?i)\b(?:never|not|no|don'?t|until|unless|when|whenever|if|only|before|after)\b");
        self.says.iter().flat_map(|said| said.split([';', ',', '.', ':'])).any(|part| stops.is_match(part) && !unless.is_match(part))
    }

    fn names(&self, id: &str) -> bool {
        pattern!(ID_CITE_SRC).find_iter(self.text).any(|found| found.as_str() == id)
    }
}

/// The `loop_rulings` of `.ai/config.yml` still in force: a decision of that id exists, none supersedes it whole, and no
/// later one in force says the loop stops and names it.
pub fn open_loops(root: &str) -> Vec<String> {
    let mut wanted = loop_rulings(root);
    if wanted.is_empty() {
        return wanted;
    }
    let decisions = decisions(root);
    let texts: Vec<String> = decisions.iter().map(|(_, text)| text.clone()).collect();
    let retired = superseded_ids(&texts);
    let present = |id: &str| decisions.iter().any(|(file, _)| file.starts_with(&format!("{id}-")) || *file == format!("{id}.md"));
    let rulings: Vec<Ruling> = texts.iter().filter_map(|text| Ruling::read(text)).filter(|ruling| !retired.contains(&ruling.id)).collect();
    let stops: Vec<&Ruling> = rulings.iter().filter(|ruling| ruling.stops_the_loop()).collect();
    let ended = |id: &str| {
        let made = rulings.iter().find(|ruling| ruling.id == id).map(|ruling| &ruling.made);
        made.is_some_and(|made| stops.iter().any(|stop| stop.made > *made && stop.names(id)))
    };
    wanted.retain(|id| present(id) && !retired.contains(id) && !ended(id));
    wanted
}
