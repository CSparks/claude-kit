//! `q gates question --check "<label>"` and `--check-text "<text>"`: the recorded decisions and open tickets the
//! questionnaire gates would find, so they are cited before the questionnaire is written.

use hook_dispatch_rules::question_clause_grounding::{clause_matches, index_clauses, CLAUSE_BAR};
use hook_dispatch_rules::store_docs::{store_docs, StoreDoc};
use kit_base::jstext::number_text;
use kit_store::command::Answer;
use kit_store::dispatch::question_checks::{GROUNDED_CLAUSE_SCORE, GROUNDED_CLAUSE_SHOWN};
use kit_store::questions::question_grounding::{label_matches, option_stems, Doc};

use crate::{failed, head, Dry};

const TITLE_SHOWN: usize = 90;

/// The records searched, or the answer that says why there is no search.
fn records(dry: &Dry, words: &[String], usage: &str) -> Result<Vec<StoreDoc>, Answer> {
    if words.is_empty() {
        return Err(failed(usage.to_string()));
    }
    store_docs(&dry.env, &dry.store_root).map_err(|why| failed(format!("q gates question: the store of {} could not be read: {why}", dry.store_root)))
}

pub fn check_labels(dry: &Dry, labels: &[String]) -> Answer {
    let usage = "q gates question --check: give at least one option label, e.g. q gates question --check \"Share meshes across cells\"";
    let docs: Vec<Doc> = match records(dry, labels, usage) {
        Ok(docs) => docs.into_iter().map(|found| found.doc).collect(),
        Err(answer) => return answer,
    };
    let mut stdout = String::new();
    for (label, matches) in labels.iter().zip(label_matches(&docs, labels)) {
        stdout += &format!("{label}\n");
        if matches.is_empty() {
            stdout += "  none: the gate finds no decision or open ticket for this label\n";
        }
        stdout.extend(matches.iter().map(|m| format!("  {} ({}) \"{}\"\n", m.id, m.kind, head(&m.title, TITLE_SHOWN))));
    }
    Answer { stdout, ..Answer::default() }
}

pub fn check_texts(dry: &Dry, texts: &[String]) -> Answer {
    let usage = "q gates question --check-text: give the question text, e.g. q gates question --check-text \"Should a scene render read the Song tempo?\"";
    let docs = match records(dry, texts, usage) {
        Ok(docs) => docs,
        Err(answer) => return answer,
    };
    let index = index_clauses(&docs, option_stems);
    let mut stdout = String::new();
    for text in texts {
        stdout += &format!("{text}\n");
        let matches = clause_matches(text, &index, CLAUSE_BAR);
        if matches.is_empty() {
            stdout += "  none: no decision clause shares enough words with this text\n";
        }
        stdout.extend(matches.iter().map(|m| {
            format!(
                "  {} (decision) \"{}\"\n    clause: \"{}\"\n    score {} (gate blocks at {GROUNDED_CLAUSE_SCORE}), rare stems: {}; all matched: {}\n",
                m.id,
                head(&m.title, TITLE_SHOWN),
                head(&m.clause, GROUNDED_CLAUSE_SHOWN),
                number_text(m.score),
                m.rare.join(", "),
                m.stems.join(", ")
            )
        }));
    }
    Answer { stdout, ..Answer::default() }
}
