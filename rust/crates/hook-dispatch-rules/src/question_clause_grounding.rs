//! Does the text of a questionnaire restate a clause a decision already ruled (hooks/lib/question-clause-grounding.mjs).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::ids::ID_CITE_SRC;
use kit_base::jstext;
use kit_store::dispatch::question_checks::*;
use kit_store::questions::question_grounding::{folded_stems, option_stems, Stems};
use kit_store::questions::stem_rarity::StemRarity;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;
use serde_json::Value;

use crate::js::{collapse, re, text};
use crate::shared_run::longest_shared_run;
use crate::store_docs::StoreDoc;

#[derive(Clone, Debug, PartialEq)]
pub struct Clause {
    pub n: u64,
    pub clause: String,
}

fn tidy(text: &str) -> String {
    jstext::trim(&collapse(text)).to_string()
}

fn decision_paragraph(text: &str) -> Option<&str> {
    let head = re!(r"(?i)\*\*Decision:\*\*").find(text)?;
    let rest = &text[head.end()..];
    let end = re!(r"(?i)\n\s*\*\*[A-Za-z][\w -]*:\*\*").find(rest).map_or(rest.len(), |m| m.start());
    Some(&rest[..end])
}

struct Start {
    n: u64,
    from: usize,
    to: usize,
}

/// A number starts a clause at the start of the text or after the end of a sentence, clause or line, and in run.
fn clause_starts(body: &str) -> Vec<Start> {
    let mut starts: Vec<Start> = Vec::new();
    for found in re!(r"\((\d+)\)").captures_iter(body) {
        let whole = found.get(0).expect("a match has a whole");
        let head = &body[..whole.start()];
        let before = head.trim_end_matches(jstext::is_space);
        let n: u64 = found[1].parse().unwrap_or(u64::MAX);
        let opens = before.is_empty() || re!(r"(?:[.;:!?,)]|\n)$").is_match(before) || re!(r"\n\s*$").is_match(head);
        if opens && starts.last().is_none_or(|last| last.n.checked_add(1) == Some(n)) {
            starts.push(Start { n, from: whole.start(), to: whole.end() });
        }
    }
    starts
}

/// `body.split(/(?<=[.;])\s+/)`: each break matches one mark and the space after it, the mark stays with its sentence.
fn sentences_after<'a>(body: &'a str, breaks: &Regex) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut from = 0;
    for found in breaks.find_iter(body) {
        let mark = found.as_str().chars().next().map_or(0, char::len_utf8);
        parts.push(&body[from..found.start() + mark]);
        from = found.end();
    }
    parts.push(&body[from..]);
    parts
}

/// A numbered paragraph keeps each clause's own number (text before the first is clause 0); else sentences from 1.
pub fn numbered_clauses(text: &str) -> Vec<Clause> {
    let Some(body) = decision_paragraph(text).filter(|b| !b.is_empty()) else { return Vec::new() };
    let starts = clause_starts(body);
    let found: Vec<Clause> = if starts.is_empty() {
        sentences_after(body, re!(r"[.;]\s+")).iter().enumerate().map(|(i, p)| Clause { n: i as u64 + 1, clause: tidy(p) }).collect()
    } else {
        let mut list = vec![Clause { n: 0, clause: tidy(&body[..starts[0].from]) }];
        for (i, start) in starts.iter().enumerate() {
            let end = starts.get(i + 1).map_or(body.len(), |next| next.from);
            list.push(Clause { n: start.n, clause: tidy(&body[start.to..end]) });
        }
        list
    };
    found.into_iter().filter(|c| !c.clause.is_empty()).collect()
}

pub fn decision_clauses(text: &str) -> Vec<String> {
    numbered_clauses(text).into_iter().map(|c| c.clause).collect()
}

/// The question's sentences and each option description.
pub fn question_restatement_texts(q: &Value) -> Vec<String> {
    let mut units: Vec<String> = sentences_after(text(q, "question"), re!(r"[.;?!]\s+")).iter().map(|s| jstext::trim(s).to_string()).collect();
    units.extend(q.get("options").and_then(Value::as_array).into_iter().flatten().map(|o| text(o, "description").to_string()));
    units.retain(|u| !u.is_empty());
    units
}

#[derive(Clone, Debug)]
pub struct IndexedClause {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub clause: String,
    pub stems: Stems,
}

pub struct ClauseIndex {
    pub clauses: Vec<IndexedClause>,
    pub rarity: StemRarity,
}

pub fn index_clauses(docs: &[StoreDoc], stems_of: fn(&str) -> Stems) -> ClauseIndex {
    let mut clauses = Vec::new();
    for d in docs.iter().filter(|d| d.doc.kind == "decision") {
        for Clause { n, clause } in numbered_clauses(&d.doc.text) {
            if !d.replaced.contains(&n) {
                let stems = stems_of(&clause);
                clauses.push(IndexedClause { id: d.doc.id.clone(), kind: d.doc.kind.clone(), title: d.doc.title.clone(), clause, stems });
            }
        }
    }
    let rarity = StemRarity::new(clauses.iter().map(|c| &c.stems), GROUNDED_CLAUSE_RARE_SHARE, GROUNDED_CLAUSE_RARE_MIN_DF);
    ClauseIndex { clauses, rarity }
}

fn shared_weight(index: &ClauseIndex, wanted: &Stems, clause: &IndexedClause) -> (Vec<String>, f64) {
    let stems: Vec<String> = wanted.iter().filter(|s| clause.stems.contains(s)).cloned().collect();
    let score = stems.iter().fold(0.0, |sum, s| sum + index.rarity.weight(s));
    (stems, score)
}

/// `Number(score.toFixed(2))`.
fn rounded(score: f64) -> f64 {
    format!("{score:.2}").parse().unwrap_or(score)
}

#[derive(Clone, Copy, Debug)]
pub struct ClauseBar {
    pub min_rare: usize,
    pub score: f64,
    pub phrase: usize,
}

pub const CLAUSE_BAR: ClauseBar = ClauseBar { min_rare: GROUNDED_CLAUSE_MIN_RARE, score: GROUNDED_CLAUSE_SCORE, phrase: GROUNDED_CLAUSE_PHRASE };

#[derive(Clone, Debug, PartialEq)]
pub struct ClauseMatch {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub clause: String,
    pub shared: usize,
    pub stems: Vec<String>,
    pub rare: Vec<String>,
    pub score: f64,
}

/// Highest score first, then the later id.
fn by_score(a: (f64, &str), b: (f64, &str)) -> Ordering {
    b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then_with(|| locale_compare(b.1, a.1))
}

/// The best clause per decision that the text restates, highest score first.
pub fn clause_matches(unit: &str, index: &ClauseIndex, bar: ClauseBar) -> Vec<ClauseMatch> {
    let wanted = option_stems(unit);
    if wanted.len() < GROUNDED_CLAUSE_SHARED {
        return Vec::new();
    }
    // A unit of many stems shares more by chance: past the long bound the score bar grows with its length.
    let factor = (wanted.len() as f64 / GROUNDED_CLAUSE_LONG_STEMS as f64).max(1.0);
    let mut best: Vec<ClauseMatch> = Vec::new();
    for c in &index.clauses {
        let (stems, score) = shared_weight(index, &wanted, c);
        let rare: Vec<String> = stems.iter().filter(|s| index.rarity.is_rare(s)).cloned().collect();
        let score = rounded(score);
        let restates = stems.len() >= GROUNDED_CLAUSE_SHARED
            && rare.len() >= bar.min_rare
            && score >= bar.score * factor
            && (bar.phrase == 0 || longest_shared_run(unit, &c.clause) >= bar.phrase);
        let held = best.iter().position(|m| m.id == c.id);
        if !restates || score <= held.map_or(0.0, |at| best[at].score) {
            continue;
        }
        let m = ClauseMatch { id: c.id.clone(), kind: c.kind.clone(), title: c.title.clone(), clause: c.clause.clone(), shared: stems.len(), stems, rare, score };
        match held {
            Some(at) => best[at] = m,
            None => best.push(m),
        }
    }
    best.sort_by(|a, b| by_score((a.score, &a.id), (b.score, &b.id)));
    best.truncate(GROUNDED_CLAUSE_PER_QUESTION);
    best
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nearest {
    pub id: String,
    pub title: String,
    pub clause: String,
    pub stems: Vec<String>,
    pub score: f64,
    /// "clause" or "title"; empty before a tier is given.
    pub tier: &'static str,
    /// The headers of the questions it is nearest to (`closest_decisions`).
    pub headers: Vec<String>,
}

fn cited_ids(cited: &str) -> HashSet<String> {
    static CITE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(ID_CITE_SRC).ok());
    CITE.iter().flat_map(|c| c.find_iter(cited)).map(|m| m.as_str().to_string()).collect()
}

/// The index `ranked_decisions` and `nearest_decisions` read: stems with their own suffix cut once more.
pub fn folded_index(docs: &[StoreDoc]) -> ClauseIndex {
    index_clauses(docs, folded_stems)
}

struct Ranked<'a> {
    clause: &'a IndexedClause,
    won: f64,
    stems: Vec<String>,
}

pub fn ranked_decisions(question: &Value, cited: &str, index: &ClauseIndex) -> Vec<Nearest> {
    let named = cited_ids(cited);
    let mut rows: Vec<Ranked> = index.clauses.iter().filter(|c| !named.contains(&c.id)).map(|clause| Ranked { clause, won: 0.0, stems: Vec::new() }).collect();
    let mut score_of: Vec<(String, f64)> = Vec::new();
    for wanted in question_restatement_texts(question).iter().map(|u| folded_stems(u)) {
        let mut best: Vec<(String, usize, f64, Vec<String>)> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let (stems, score) = shared_weight(index, &wanted, row.clause);
            let held = best.iter().position(|b| b.0 == row.clause.id);
            if score > held.map_or(0.0, |at| best[at].2) {
                let entry = (row.clause.id.clone(), i, score, stems);
                match held {
                    Some(at) => best[at] = entry,
                    None => best.push(entry),
                }
            }
        }
        for (id, i, score, stems) in best {
            rows[i].won += score;
            for stem in stems {
                if !rows[i].stems.contains(&stem) {
                    rows[i].stems.push(stem);
                }
            }
            match score_of.iter_mut().find(|(known, _)| *known == id) {
                Some((_, total)) => *total += score,
                None => score_of.push((id, score)),
            }
        }
    }
    let mut shown: Vec<&Ranked> = Vec::new();
    for row in &rows {
        match shown.iter().position(|s| s.clause.id == row.clause.id) {
            Some(at) if row.won > shown[at].won => shown[at] = row,
            None if row.won > 0.0 => shown.push(row),
            _ => {}
        }
    }
    let mut out: Vec<Nearest> = shown
        .into_iter()
        .map(|row| {
            let mut stems = row.stems.clone();
            stems.sort_by(|a, b| index.rarity.weight(b).partial_cmp(&index.rarity.weight(a)).unwrap_or(Ordering::Equal));
            let total = score_of.iter().find(|(id, _)| *id == row.clause.id).map_or(0.0, |(_, t)| *t);
            Nearest { id: row.clause.id.clone(), title: row.clause.title.clone(), clause: row.clause.clause.clone(), stems, score: rounded(total), tier: "", headers: Vec::new() }
        })
        .filter(|m| m.score >= GROUNDED_CLAUSE_SCORE)
        .collect();
    out.sort_by(|a, b| by_score((a.score, &a.id), (b.score, &b.id)));
    out
}

/// The decisions nearest one question by wording: the first carry their clause, the next their title only.
pub fn nearest_decisions(question: &Value, cited: &str, index: &ClauseIndex) -> Vec<Nearest> {
    let mut out = ranked_decisions(question, cited, index);
    out.truncate(NEAREST_PER_QUESTION + NEAREST_TITLES_PER_QUESTION);
    for (rank, m) in out.iter_mut().enumerate() {
        m.tier = if rank < NEAREST_PER_QUESTION { "clause" } else { "title" };
    }
    out
}

/// `nearest_decisions` of every question, one entry per decision with the headers of its questions.
pub fn closest_decisions(docs: &[StoreDoc], questions: &Value, cited: &str) -> Vec<Nearest> {
    let index = folded_index(docs);
    let mut merged: Vec<Nearest> = Vec::new();
    for q in questions.as_array().into_iter().flatten() {
        for m in nearest_decisions(q, cited, &index) {
            let header = Some(text(q, "header")).filter(|h| !h.is_empty()).map(str::to_string);
            match merged.iter().position(|seen| seen.id == m.id) {
                Some(at) => {
                    let seen = merged[at].clone();
                    let score = m.score.max(seen.score);
                    let take_new = if seen.tier != m.tier { m.tier == "clause" } else { m.score > seen.score };
                    let mut headers = seen.headers.clone();
                    headers.extend(header);
                    let lead = if take_new { m } else { seen };
                    merged[at] = Nearest { score, headers, ..lead };
                }
                None => merged.push(Nearest { headers: header.into_iter().collect(), ..m }),
            }
        }
    }
    merged.sort_by(|a, b| by_score((a.score, &a.id), (b.score, &b.id)));
    merged
}

/// The matches of every text unit whose decision id `cited` never names, one per decision.
pub fn clause_misses(docs: &[StoreDoc], questions: &Value, cited: &str, bar: ClauseBar) -> Vec<ClauseMatch> {
    let named = cited_ids(cited);
    let index = index_clauses(docs, option_stems);
    let mut misses: Vec<ClauseMatch> = Vec::new();
    for q in questions.as_array().into_iter().flatten() {
        for unit in question_restatement_texts(q) {
            for m in clause_matches(&unit, &index, bar) {
                if !named.contains(&m.id) && !misses.iter().any(|seen| seen.id == m.id) {
                    misses.push(m);
                }
            }
        }
    }
    misses
}
