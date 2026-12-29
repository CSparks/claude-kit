//! Which recorded rulings a message about a project's design is about, with the maintainer's own words from each.
//!
//! A short question ("What is the final architecture supposed to look like?") shares no word with the rulings that answer
//! it, so the messages before it count too, and a ruling gains from a well-matched one that it cites. Only the newest
//! rulings of each store are ranked.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::Env;
use kit_store::cache::Unavailable;
use kit_store::dispatch::question_checks::{BRIEF_TITLE_CENTRAL_MIN, GROUNDED_CLAUSE_RARE_MIN_DF, GROUNDED_CLAUSE_RARE_SHARE};
use kit_store::questions::question_grounding::{folded_stems, option_stems, Stems};
use kit_store::questions::stem_rarity::StemRarity;
use regex::Regex;

use crate::brief_grounding::{brief_decision_misses, decision_store_roots, judging};
use crate::js::{collapse, head16, re};
use crate::store_docs::{decisions, Decisions};

const NEWEST_RANKED: usize = 24;
/// How many tell how rare a word is.
const NEWEST_COUNTED: usize = 60;
const SHOWN: usize = 7;
/// What a word of an earlier message counts beside one of the message itself.
const EARLIER_WORD: f64 = 0.4;
/// The share of its best-matched cited ruling's score that a ruling gains.
const CITED_SHARE: f64 = 0.5;
/// A ruling this far below the best one is about something else.
const LEAST_SHARE_OF_BEST: f64 = 0.15;
const WORDS_SHOWN: usize = 220;

#[derive(Clone, Debug, PartialEq)]
pub struct Ruling {
    pub id: String,
    pub title: String,
    /// `project`, or the framework whose store holds it.
    pub source: String,
    /// What the maintainer is quoted saying, "" when the record quotes nothing.
    pub words: String,
}

/// The message asks about, or states, how something is designed or what was ruled.
pub fn is_design_talk(text: &str) -> bool {
    re!(concat!(
        r"(?i)\b(?:architect(?:ure|ural)|designs?|designed|(?:code|project|system) structure|blueprint|(?:the|that|our) (?:\w+ )?plan|supposed to|ruled|rulings?",
        r"|on (?:the )?(?:\w+ )?record|what are we (?:\w+ )?(?:doing|building|making)|(?:we|i) (?:agreed|decided|signed off))\b"
    ))
    .is_match(text)
}

/// The quoted spans of the `**Maintainer:**` and `**Later:**` paragraphs, joined.
pub fn maintainer_words(record: &str) -> String {
    let mut spans: Vec<String> = Vec::new();
    for head in re!(r"\*\*(?:Maintainer|Later):\*\*").find_iter(record) {
        let rest = &record[head.end()..];
        let end = re!(r"\n\s*\*\*[A-Za-z][\w -]*:\*\*").find(rest).map_or(rest.len(), |m| m.start());
        spans.extend(re!(r#"["“]([^"”]{2,})["”]"#).captures_iter(&rest[..end]).map(|c| collapse(&c[1])));
        spans.extend(re!(r"(?m)^[ \t]*>[ \t]*(\S.*)$").captures_iter(&rest[..end]).map(|c| collapse(&c[1])));
    }
    spans.join(" / ")
}

struct Ranked {
    ruling: Ruling,
    cites: HashSet<String>,
    own: f64,
}

/// A store's newest rulings as the ranking weighs them; `source` is the reader's to name.
struct Listed {
    id: String,
    title: String,
    words: String,
    stems: Stems,
    cites: HashSet<String>,
}

pub(crate) struct Listing {
    newest: Vec<Listed>,
    rarity: StemRarity,
}

fn number(id: &str) -> u64 {
    id.rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn wanted(said: &str, before: &[String]) -> HashMap<String, f64> {
    let mut wanted: HashMap<String, f64> = folded_stems(said).iter().map(|stem| (stem.clone(), 1.0)).collect();
    for stem in before.iter().flat_map(|text| folded_stems(text).iter().cloned().collect::<Vec<_>>()) {
        wanted.entry(stem).or_insert(EARLIER_WORD);
    }
    wanted
}

fn listing(decisions: &Decisions) -> &Listing {
    static CITE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(ID_CITE_SRC).ok());
    decisions.listing.get_or_init(|| {
        let mut docs: Vec<_> = decisions.docs.iter().map(|d| &d.doc).collect();
        docs.sort_by_key(|d| std::cmp::Reverse(number(&d.id)));
        docs.truncate(NEWEST_COUNTED);
        let summary = |text: &str| re!(r"(?m)^summary: (.*)$").captures(text).map_or(String::new(), |c| c[1].to_string());
        let newest: Vec<Listed> = docs
            .iter()
            .map(|d| {
                let words = maintainer_words(&d.text);
                let stems = folded_stems(&format!("{} {} {words}", d.title, summary(&d.text)));
                let cites = CITE.iter().flat_map(|c| c.find_iter(&d.text)).map(|m| m.as_str().to_string()).filter(|id| *id != d.id).collect();
                Listed { id: d.id.clone(), title: d.title.clone(), words, stems, cites }
            })
            .collect();
        let rarity = StemRarity::new(newest.iter().map(|d| &d.stems), GROUNDED_CLAUSE_RARE_SHARE, GROUNDED_CLAUSE_RARE_MIN_DF);
        Listing { newest, rarity }
    })
}

fn ranked(source: &str, root: &str, env: &Env, wanted: &HashMap<String, f64>) -> Result<Vec<Ranked>, Unavailable> {
    let kept = decisions(env, root)?;
    let listing = listing(&kept);
    Ok(listing
        .newest
        .iter()
        .take(NEWEST_RANKED)
        .map(|d| {
            let shared: f64 = d.stems.iter().filter_map(|stem| Some(wanted.get(stem)? * listing.rarity.weight(stem))).sum();
            Ranked {
                cites: d.cites.clone(),
                own: shared / (d.stems.len().max(1) as f64).sqrt(),
                ruling: Ruling { id: d.id.clone(), title: d.title.clone(), source: source.to_string(), words: d.words.clone() },
            }
        })
        .collect())
}

/// The rulings a design message is about, best first. `before` holds the messages that came before it.
fn about(said: &str, before: &[String], stores: &[(String, String)], env: &Env) -> Result<Vec<Ruling>, Unavailable> {
    let wanted = wanted(said, before);
    let mut all = Vec::new();
    for (source, root) in stores {
        all.extend(ranked(source, root, env, &wanted)?);
    }
    let own: HashMap<String, f64> = all.iter().map(|r| (r.ruling.id.clone(), r.own)).collect();
    let mut scored: Vec<(f64, Ruling)> = all
        .into_iter()
        .map(|r| {
            let cited = r.cites.iter().filter_map(|id| own.get(id)).copied().fold(0.0, f64::max);
            (r.own + CITED_SHARE * cited, r.ruling)
        })
        .collect();
    // A stable sort: the newer of two equal rulings stays first.
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal));
    let least = scored.first().map_or(0.0, |(best, _)| best * LEAST_SHARE_OF_BEST);
    Ok(scored.into_iter().filter(|(score, _)| *score > 0.0 && *score >= least).map(|(_, ruling)| ruling).collect())
}

/// The rulings to put before the session: those of a design message, and those any message restates by title.
pub fn design_rulings(root: &str, said: &str, before: &[String], env: &Env, kit_root: &str) -> Result<Vec<Ruling>, Unavailable> {
    if is_design_talk(said) {
        let mut found = about(said, before, &decision_store_roots(root, env, kit_root), env)?;
        found.truncate(SHOWN);
        return Ok(found);
    }
    let stems = option_stems(said);
    if stems.len() < BRIEF_TITLE_CENTRAL_MIN {
        return Ok(Vec::new());
    }
    // The brief matcher weighs every word of every ruling: it is asked only where a title has the words it needs.
    let mut words = HashMap::new();
    for (_, store) in decision_store_roots(root, env, kit_root) {
        let kept = decisions(env, &store)?;
        let shared = |title: &Stems| title.iter().filter(|stem| stems.contains(stem)).count();
        let near = kept.docs.iter().zip(&judging(&kept).docs).filter(|(_, judged)| shared(&judged.title_stems) >= BRIEF_TITLE_CENTRAL_MIN);
        words.extend(near.map(|(d, _)| (d.doc.id.clone(), maintainer_words(&d.doc.text))));
    }
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let named = brief_decision_misses(root, said, env, kit_root)?;
    Ok(named.into_iter().map(|m| Ruling { words: words.remove(&m.id).unwrap_or_default(), id: m.id, title: m.title, source: m.source }).collect())
}

/// One line for a ruling: the record's title, and what the maintainer is quoted saying.
pub fn ruling_line(ruling: &Ruling) -> String {
    let words = match ruling.words.as_str() {
        "" => "no words of his are quoted".to_string(),
        words if words.chars().count() > WORDS_SHOWN => format!("his words: \"{}...\"", head16(words, WORDS_SHOWN)),
        words => format!("his words: \"{words}\""),
    };
    format!("  {} ({}) {} | {words}", ruling.id, ruling.source, ruling.title)
}
