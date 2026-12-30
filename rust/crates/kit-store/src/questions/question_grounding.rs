//! Does a questionnaire option contradict or repeat something the project already recorded (hooks/lib/question-grounding.mjs)?
//! Each option label is cut to word stems and compared with every decision and open ticket; a match rests on the document's
//! subject, and the best matches must be cited by id.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

use super::generic_stems::GENERIC_STEMS;
use super::stem_rarity::StemRarity;
use crate::dispatch::question_checks::{
    GROUNDED_DISTINCT_MIN_DF, GROUNDED_DISTINCT_SHARE, GROUNDED_MIN_DISTINCT, GROUNDED_MIN_SHARED, GROUNDED_MIN_TITLE, GROUNDED_MIN_WORD,
    GROUNDED_PER_OPTION, GROUNDED_TITLE_COVER_MIN, RECOMMENDED_MARKER,
};
use crate::js::pattern;

const STOPWORDS: &[&str] = &[
    "about", "across", "after", "again", "also", "avoid", "both", "build", "change", "check", "create", "defer", "does", "each", "else", "every",
    "from", "have", "here", "instead", "into", "just", "keep", "later", "leave", "make", "more", "most", "need", "none", "only", "option", "other",
    "over", "proceed", "rather", "same", "skip", "some", "than", "that", "them", "then", "this", "those", "unless", "until", "using", "wait", "want", "what",
    "when", "which", "while", "will", "with", "without", "would", "your",
];
const BODY_MATCH_MIN_SHARED: usize = 3;
const FOLD_MIN_STEM: usize = 4;

static WORD: LazyLock<Regex> = LazyLock::new(|| crate::js::regex(&format!("[a-z]{{{GROUNDED_MIN_WORD},}}")));

/// A set of stems that keeps the order each was first met in.
#[derive(Clone, Debug, Default)]
pub struct Stems {
    list: Vec<String>,
    set: HashSet<String>,
}

impl Stems {
    pub fn contains(&self, stem: &str) -> bool {
        self.set.contains(stem)
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, String> {
        self.list.iter()
    }
}

impl<'a> IntoIterator for &'a Stems {
    type Item = &'a String;
    type IntoIter = std::slice::Iter<'a, String>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

impl FromIterator<String> for Stems {
    fn from_iter<I: IntoIterator<Item = String>>(stems: I) -> Stems {
        let mut out = Stems::default();
        for stem in stems {
            if out.set.insert(stem.clone()) {
                out.list.push(stem);
            }
        }
        out
    }
}

fn cut_suffix(word: &str) -> String {
    pattern!(r"(?:ing|ed|es|s|e)$").replace(word, "").into_owned()
}

/// Words of GROUNDED_MIN_WORD letters or more, stopwords dropped, suffixes cut.
pub fn option_stems(text: &str) -> Stems {
    let lower = text.to_lowercase();
    WORD.find_iter(&lower)
        .map(|m| m.as_str())
        .filter(|w| !STOPWORDS.contains(w))
        .map(cut_suffix)
        .filter(|stem| !GENERIC_STEMS.contains(&stem.as_str()))
        .collect()
}

/// `option_stems` with each stem's own suffix cut once more, so a plural and its singular meet. For a listing, never a block.
pub fn folded_stems(text: &str) -> Stems {
    option_stems(text)
        .iter()
        .map(|stem| {
            let cut = cut_suffix(stem);
            if cut.len() >= FOLD_MIN_STEM { cut } else { stem.clone() }
        })
        .collect()
}

pub fn grounding_label(option: &Value) -> String {
    let label = option.get("label").and_then(Value::as_str).unwrap_or("");
    jstext::trim(&label.replacen(RECOMMENDED_MARKER, "", 1)).to_string()
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub text: String,
}

struct Indexed<'a> {
    doc: &'a Doc,
    title: Stems,
    all: Stems,
}

/// `localeCompare` for ids: punctuation, then digits, then letters without case; lower case first on a tie.
fn locale_order(a: &str, b: &str) -> Ordering {
    let primary = |c: char| (if c.is_alphabetic() { 2 } else { u8::from(c.is_numeric()) }, c.to_ascii_lowercase());
    a.chars().map(primary).cmp(b.chars().map(primary)).then_with(|| a.chars().map(char::is_uppercase).cmp(b.chars().map(char::is_uppercase)))
}

fn matches_for<'a>(indexed: &'a [Indexed<'a>], rarity: &StemRarity, label: &str) -> Vec<(&'a Doc, Vec<String>)> {
    let wanted = option_stems(label);
    if wanted.len() < GROUNDED_MIN_SHARED {
        return Vec::new();
    }
    let overlap = |stems: &Stems| wanted.iter().filter(|s| stems.contains(s)).count();
    let mut found: Vec<(&Indexed, usize, usize)> = indexed
        .iter()
        .filter_map(|d| {
            let (shared, in_title) = (overlap(&d.all), overlap(&d.title));
            let distinct = wanted.iter().filter(|s| d.all.contains(s) && rarity.is_rare(s)).count();
            let restates_title = in_title >= GROUNDED_TITLE_COVER_MIN && in_title == wanted.len();
            let on_subject = in_title > GROUNDED_MIN_TITLE || shared >= BODY_MATCH_MIN_SHARED;
            let matched = shared >= GROUNDED_MIN_SHARED && in_title >= GROUNDED_MIN_TITLE && on_subject;
            (matched && (distinct >= GROUNDED_MIN_DISTINCT || restates_title)).then_some((d, shared, in_title))
        })
        .collect();
    found.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)).then_with(|| locale_order(&b.0.doc.id, &a.0.doc.id)));
    found
        .into_iter()
        .take(GROUNDED_PER_OPTION)
        .map(|(d, _, _)| (d.doc, wanted.iter().filter(|s| d.all.contains(s)).cloned().collect()))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Miss {
    pub option: String,
    pub id: String,
    pub kind: String,
    pub title: String,
    pub words: Vec<String>,
}

fn index(docs: &[Doc]) -> (Vec<Indexed<'_>>, StemRarity) {
    let indexed: Vec<Indexed> = docs
        .iter()
        .map(|doc| Indexed { doc, title: option_stems(&doc.title), all: option_stems(&format!("{} {}", doc.title, doc.text)) })
        .collect();
    let rarity = StemRarity::new(indexed.iter().map(|d| &d.all), GROUNDED_DISTINCT_SHARE, GROUNDED_DISTINCT_MIN_DF);
    (indexed, rarity)
}

/// What each option label matches, in the order of the labels.
pub fn label_matches(docs: &[Doc], labels: &[String]) -> Vec<Vec<Miss>> {
    let (indexed, rarity) = index(docs);
    let matches = |label: &String| {
        let option = grounding_label(&serde_json::json!({ "label": label }));
        let found = matches_for(&indexed, &rarity, &option).into_iter();
        found.map(|(doc, words)| Miss { option: option.clone(), id: doc.id.clone(), kind: doc.kind.clone(), title: doc.title.clone(), words }).collect()
    };
    labels.iter().map(matches).collect()
}

/// The matches of every option not named by id in `cited`, one per document.
pub fn grounding_misses(docs: &[Doc], questions: &Value, cited: &str) -> Vec<Miss> {
    static CITE: LazyLock<Regex> = LazyLock::new(|| crate::js::regex(ID_CITE_SRC));
    let named: HashSet<&str> = CITE.find_iter(cited).map(|m| m.as_str()).collect();
    let (indexed, rarity) = index(docs);
    let mut misses: Vec<Miss> = Vec::new();
    let list = |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
    for question in list(Some(questions)) {
        for option in list(question.get("options")) {
            let label = grounding_label(&option);
            for (doc, words) in matches_for(&indexed, &rarity, &label) {
                if !named.contains(doc.id.as_str()) && !misses.iter().any(|m| m.id == doc.id) {
                    misses.push(Miss { option: label.clone(), id: doc.id.clone(), kind: doc.kind.clone(), title: doc.title.clone(), words });
                }
            }
        }
    }
    misses
}
