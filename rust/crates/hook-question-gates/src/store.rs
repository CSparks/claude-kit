//! The gates that judge the questionnaire against the project's records, read from the database: reask-gate,
//! ids-described-gate, question-grounded-gate, decision-gate and speaker-names-gate.

use std::collections::HashSet;

use hook_dispatch_rules::question_clause_grounding::{clause_misses, closest_decisions, Nearest, CLAUSE_BAR};
use hook_dispatch_rules::shared_run::longest_shared_run;
use hook_dispatch_rules::stems::{stem_words, stems};
use hook_dispatch_rules::store_docs::{store_docs, StoreDoc};
use hook_reply_rules::question_text::{asked as asked_text, description, header, label, list, options, question, whole};
use hook_reply_rules::stop::or_empty;
use kit_base::ids::ID_CITE_SRC;
use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_store::cache::{items, project_documents, project_items, Document, Query};
use kit_store::dispatch::superseded_decisions::{retired_status, superseded_ids};
use kit_store::questions::question_asks::{asked_entries, cites_id, question_matches, resolution_text, stamp_ask, words};
use kit_store::questions::question_grounding::{folded_stems, grounding_misses, Doc};
use kit_store::tickets::frontmatter::{field, split_frontmatter};
use kit_store::tickets::gate_tokens::{OPTIONS_CHECKED, OPTIONS_CHECKED_IDS, RE_ASK};
use serde_json::{json, Value};

use crate::patterns::pattern;
use crate::{refused, Asked, Said};

const MS_PER_DAY: i64 = 86_400_000;
const REASK_WINDOW_DAYS: i64 = 7;
const IDS_MIN_HITS: usize = 2;
const MAX_TITLE_SHOWN: usize = 90;
const MAX_SHOWN: usize = 6;
const CLAUSE_SHOWN: usize = 160;
const CLOSEST_WORDS_SHOWN: usize = 6;
const DECISION_HIT_CHARS: usize = 240;
const MIN_TITLE_SHARED: usize = 2;
const MIN_BODY_SHARED: usize = 4;
const RELATED_SHOWN: usize = 3;
const MIN_RESTATED_WORDS: usize = 3;
const TAGGED_RUN: usize = 4;
const HITS_SHOWN: usize = 8;
const SENTENCE_SHOWN_CHARS: usize = 200;
const SPEAKER_RULE_ID: &str = "RDG-D177";

fn head(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

fn documents(asked: &Asked, stores: &[&str]) -> Result<Vec<Document>, String> {
    let env = &asked.call.env;
    or_empty(env, &asked.root, project_documents(env, &asked.root, stores, &[])).map_err(|e| e.to_string())
}

fn searchable(asked: &Asked) -> Result<Vec<StoreDoc>, String> {
    let env = &asked.call.env;
    or_empty(env, &asked.root, store_docs(env, &asked.root)).map_err(|e| e.to_string())
}

fn absolute(asked: &Asked, file: &str) -> String {
    jspath::join(Style::native(), &[&asked.root, ".ai", file])
}

pub(crate) fn reask(asked: &Asked) -> Result<Said, String> {
    let check = "reask-gate";
    let questions = list(asked.questions);
    if questions.is_empty() || !asked.call.adopted() || questions.iter().any(|q| RE_ASK.is_in(&whole(q))) {
        return Ok(Said::default());
    }
    let open = documents(asked, &["questions"])?;
    let matched = open.iter().filter(|d| matches!(d.status.as_str(), "open" | "todo" | "doing")).filter(|d| {
        questions.iter().any(|q| cites_id(&whole(q), &d.id) || question_matches(&asked_text(q), &d.body, &d.id))
    });
    let session = asked.call.payload.session_id();
    let cutoff = asked.call.clock.now_ms - REASK_WINDOW_DAYS * MS_PER_DAY;
    let mut hits = Vec::new();
    let mut unstamped = Vec::new();
    let today: String = asked.call.iso_now().chars().take("0000-00-00".len()).collect();
    for found in matched {
        let file = absolute(asked, &found.file);
        if asked.call.excluded(check, &file) {
            continue;
        }
        // The file itself: a stamp written a moment ago may not have reached the database.
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let last = asked_entries(&text).pop();
        if let Some(last) = &last {
            if last.session != session && resolution_text(&text).is_empty() && date_parse(&last.date, 0).is_some_and(|at| at >= cutoff) {
                hits.push(format!("  {} ({file}) — asked by session {} on {}, no Resolution recorded yet.", found.id, last.session, last.date));
            }
        }
        if !session.is_empty() && !last.is_some_and(|l| l.session == session && l.date == today) {
            unstamped.push((file, text));
        }
    }
    if !hits.is_empty() {
        hits.insert(0, "BLOCKED: this questionnaire re-asks the maintainer something another session already asked.".to_string());
        hits.extend([
            "Read that session's answer (or ask it to write the Resolution: t resolve <id> \"<answer>\") instead of asking again.".to_string(),
            "To ask anyway, put `[re-ask: <reason>]` in the question text.".to_string(),
            asked.footer(check),
        ]);
        return Ok(refused(hits));
    }
    for (file, text) in unstamped {
        std::fs::write(&file, stamp_ask(&text, session, asked.call.clock.now_ms)).map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(Said::default())
}

fn strip_options_checked(text: &str) -> String {
    pattern!(r"(?i)\[options-checked:[^\]]*\]").replace_all(text, " ").into_owned()
}

fn cited_ids(text: &str) -> Vec<String> {
    let id = regex::Regex::new(ID_CITE_SRC).expect("fixed pattern");
    id.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

/// The ids named inside the `[options-checked: ...]` tags that are in force.
fn governing(text: &str, live: &HashSet<&str>) -> usize {
    let tags = pattern!(r"(?i)\[options-checked:[^\]]*\]").find_iter(text);
    tags.flat_map(|tag| cited_ids(tag.as_str())).filter(|id| live.contains(id.as_str())).count()
}

/// A question's own title, else its `**Q:**` line.
fn question_title(text: &str) -> Option<String> {
    let front = split_frontmatter(text).map_or("", |split| split.fm);
    let titled = Some(field(front, "title")).filter(|t| !t.is_empty());
    titled.or_else(|| Some(pattern!(r"\*\*Q:\*\*\s*([^\n]+)").captures(text)?[1].to_string()))
}

/// An item's title by id: this project's store first, then the store whose key prefixes the id.
fn item_title(asked: &Asked, id: &str) -> Result<Option<String>, String> {
    let env = &asked.call.env;
    let ids = [id];
    let here = or_empty(env, &asked.root, project_items(env, &asked.root, Query { ids: &ids, ..Query::default() })).map_err(|e| e.to_string())?;
    if let Some((item, path)) = here.first() {
        if item.store == "questions" {
            if let Some(title) = std::fs::read_to_string(path).ok().and_then(|text| question_title(&text)) {
                return Ok(Some(title));
            }
        }
    }
    let mut found = here.into_iter().map(|(item, _)| item).next();
    if found.is_none() {
        let key = id.split('-').next().unwrap_or("");
        found = items(env, &Query { scope: key, ids: &ids, ..Query::default() }).unwrap_or_default().into_iter().next();
    }
    Ok(found.map(|item| {
        if !item.title.is_empty() {
            return item.title;
        }
        let name = item.file.rsplit('/').next().unwrap_or("");
        name.strip_prefix(&format!("{id}-")).and_then(|n| n.strip_suffix(".md")).unwrap_or("").replace('-', " ")
    }))
}

pub(crate) fn ids_described(asked: &Asked) -> Result<Said, String> {
    let check = "ids-described";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let id = pattern!(r"(?-u:\b)[A-Z][A-Z0-9]+-[TDQ][0-9]{1,4}(?-u:\b)");
    let mut lines = Vec::new();
    for q in list(asked.questions) {
        let text = strip_options_checked(&whole(q));
        let said = stems(&id.replace_all(&text, " "));
        let mut seen = HashSet::new();
        for found in id.find_iter(&text).map(|m| m.as_str()).filter(|m| seen.insert(*m)) {
            let Some(title) = item_title(asked, found)?.filter(|t| !t.is_empty()) else { continue };
            let wanted = stem_words(&id.replace_all(&title, " "));
            let needed = IDS_MIN_HITS.min(wanted.len());
            let present: Vec<&str> = wanted.iter().filter(|(stem, _)| said.contains(stem)).map(|(_, word)| word.as_str()).collect();
            if present.len() >= needed {
                continue;
            }
            let looked: Vec<&str> = wanted.iter().map(|(_, word)| word.as_str()).collect();
            let list_of = |words: &[&str]| if words.is_empty() { "none".to_string() } else { words.join(", ") };
            let plain = id.replace_all(&title, " ").split_whitespace().collect::<Vec<_>>().join(" ");
            lines.extend([
                format!("  {found} — \"{}\"", head(&title, MAX_TITLE_SHOWN)),
                format!("    looked for {needed} of its title words: {} (plural and hyphen forms match)", list_of(&looked)),
                format!("    found: {}", list_of(&present)),
                format!("    paste: \"{} ({found})\"", head(&plain, MAX_TITLE_SHOWN)),
            ]);
        }
    }
    if lines.is_empty() {
        return Ok(Said::default());
    }
    lines.insert(0, "BLOCKED: this questionnaire names an item by id without saying what it is (KIT-D128: the maintainer does not know items by id).".to_string());
    lines.extend([
        String::new(),
        "Fix: describe each item in plain words in the same question (its subject and what it does), then the id may follow as a pointer;".to_string(),
        "or, when the id only records that you checked it, move it into the tag [options-checked: <ids> govern this; no other recorded decision applies].".to_string(),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

/// The questionnaire without the author's `[options-checked: ...]` claims, which are never text to match.
fn without_tags(questions: &Value) -> Value {
    let judged = list(questions).iter().map(|q| {
        let mut q = q.clone();
        let stripped: Vec<Value> = options(&q)
            .iter()
            .map(|o| {
                let mut o = o.clone();
                o["label"] = json!(strip_options_checked(label(&o)));
                o["description"] = json!(strip_options_checked(description(&o)));
                o
            })
            .collect();
        q["header"] = json!(strip_options_checked(header(&q)));
        q["question"] = json!(strip_options_checked(question(&q)));
        q["options"] = Value::Array(stripped);
        q
    });
    Value::Array(judged.collect())
}

fn excerpt(clause: &str, stems: &[String], width: usize) -> String {
    let text = clause.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= width {
        return text;
    }
    let words: Vec<(&str, usize, usize)> = text
        .split(' ')
        .map(|w| (w, w.chars().count(), usize::from(folded_stems(w).iter().any(|s| stems.contains(s)))))
        .collect();
    let (mut best, mut most) = ((0, 0), None);
    for from in 0..words.len() {
        let (mut to, mut length, mut hits) = (from, 0, 0);
        while to < words.len() && length + words[to].1 < width {
            length += words[to].1 + 1;
            hits += words[to].2;
            to += 1;
        }
        if most.is_none_or(|m| hits > m) {
            (best, most) = ((from, to), Some(hits));
        }
    }
    let body: Vec<&str> = words[best.0..best.1].iter().map(|w| w.0).collect();
    let before = if best.0 > 0 { "…" } else { "" };
    let after = if best.1 < words.len() { "…" } else { "" };
    format!("{before}{}{after}", body.join(" "))
}

fn advisory(closest: &[Nearest]) -> String {
    let title = |m: &Nearest| head(&m.title, MAX_TITLE_SHOWN);
    let mut lines = vec!["Recorded decisions nearest this questionnaire by shared words (context, not a block; a ruling that says the same in other words shares few, so read each with q show <id>: when one already answers a question here, act on it and cite it, never ask it again; the clause shown is the nearest by wording, not always the one that governs):".to_string()];
    lines.extend(closest.iter().filter(|m| m.tier == "clause").map(|m| {
        let shared: Vec<&str> = m.stems.iter().take(CLOSEST_WORDS_SHOWN).map(String::as_str).collect();
        format!("  {} \"{}\" — nearest the {} question: \"{}\" (score {}; shared words: {})", m.id, title(m), m.headers.join(", "), excerpt(&m.clause, &m.stems, CLAUSE_SHOWN), m.score, shared.join(", "))
    }));
    if closest.iter().any(|m| m.tier == "title") {
        lines.push("Also near, title only (the scores here sit on a plateau of common words, so a title is the quick read):".to_string());
    }
    lines.extend(closest.iter().filter(|m| m.tier == "title").map(|m| format!("  {} \"{}\" — {} (score {})", m.id, title(m), m.headers.join(", "), m.score)));
    lines.join("\n")
}

pub(crate) fn grounded(asked: &Asked) -> Result<Said, String> {
    let check = "question-grounded";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let mut cited: Vec<String> = list(asked.questions).iter().map(whole).collect();
    let spoken = cited.join("\n");
    cited.push(asked.turn.as_ref().map(|t| t.prose.clone()).unwrap_or_default());
    let cited = cited.join("\n");
    let docs = searchable(asked)?;
    let live: HashSet<&str> = docs.iter().map(|d| d.doc.id.as_str()).collect();
    let judged = without_tags(asked.questions);
    let tagged = OPTIONS_CHECKED.is_in(&cited) || governing(&cited, &live) > 0;
    let plain: Vec<Doc> = docs.iter().map(|d| d.doc.clone()).collect();
    let misses = if tagged { Vec::new() } else { grounding_misses(&plain, &judged, &cited) };
    let restated = clause_misses(&docs, &judged, &cited, CLAUSE_BAR);
    let first = misses.first().map(|m| (&m.title, &m.id)).or_else(|| restated.first().map(|m| (&m.title, &m.id)));
    let Some((first_title, first_id)) = first else {
        let closest = closest_decisions(&docs, &judged, &spoken);
        let context = (!closest.is_empty()).then(|| advisory(&closest));
        return Ok(Said { refusal: None, context });
    };
    let mut lines = vec!["BLOCKED: the questionnaire matches a recorded decision or open ticket it does not cite (KIT-T936, KIT-T1215).".to_string()];
    lines.extend(misses.iter().take(MAX_SHOWN).map(|m| {
        format!("  {} ({}) \"{}\" — matched by the option \"{}\" (shared words: {})", m.id, m.kind, head(&m.title, MAX_TITLE_SHOWN), m.option, m.words.join(", "))
    }));
    lines.extend(restated.iter().take(MAX_SHOWN).map(|m| {
        format!("  {} (decision) \"{}\" — the question text restates its clause: \"{}\" (matched words: {}; matched rare words: {}; score {})", m.id, head(&m.title, MAX_TITLE_SHOWN), head(&m.clause, CLAUSE_SHOWN), m.stems.join(", "), m.rare.join(", "), m.score)
    }));
    lines.extend([
        String::new(),
        "The maintainer already ruled on, or filed, work like this; offering it fresh makes him re-decide a settled point.".to_string(),
        "Read each item (q show <id>), then in the question text or an option description say what it is in plain words and cite it:".to_string(),
        format!("  \"{} ({first_id})\" — and let the options build on it, never restate it as new.", head(first_title, MAX_TITLE_SHOWN)),
        format!("When none governs the options, add {} to the question text and name each decision listed above in it with why it does not apply.", OPTIONS_CHECKED.form),
        format!("When some govern them, add {} naming every decision listed above (a decision in force, as q show reads it): a tag clears a listed decision only by naming it.", OPTIONS_CHECKED_IDS.form),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

struct Decision {
    id: String,
    file: String,
    title: String,
    summary: String,
    hit: String,
}

/// `Decision: <first paragraph of the Decision section>`, clipped.
fn decision_hit(body: &str) -> String {
    let Some(found) = pattern!(r"\*\*Decision:\*\*\s*((?s:.*?))(?:\n\s*\n|$)").captures(body) else { return String::new() };
    let text = found[1].split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > DECISION_HIT_CHARS {
        return format!("Decision: {}…", head(&text, DECISION_HIT_CHARS - 1));
    }
    format!("Decision: {text}")
}

/// The decisions in force.
fn decisions(asked: &Asked) -> Result<Vec<Decision>, String> {
    let named = pattern!(r"^decisions/[^/]*-D[0-9]+[^/]*\.md$");
    let found: Vec<Document> = documents(asked, &["decisions"])?
        .into_iter()
        .filter(|d| named.is_match(&d.file) && !retired_status(&d.status) && d.superseded_by.is_empty())
        .collect();
    let texts: Vec<String> = found.iter().map(|d| format!("---\nsupersedes: {}\n---\n{}\n", d.supersedes, d.body)).collect();
    let replaced = superseded_ids(&texts);
    let kept = found.into_iter().filter(|d| !replaced.contains(&d.id));
    Ok(kept.map(|d| Decision { file: absolute(asked, &d.file), hit: decision_hit(&d.body), id: d.id, title: d.title, summary: d.summary }).collect())
}

fn shared(mine: &HashSet<String>, theirs: &HashSet<String>) -> usize {
    mine.intersection(theirs).count()
}

fn listing(found: &[&Decision]) -> Vec<String> {
    found.iter().map(|d| {
        let hit = if d.hit.is_empty() { String::new() } else { format!("\n    {}", d.hit) };
        format!("  {} — {}{hit}", d.id, d.title)
    }).collect()
}

/// A long question is a summary: judged sentence by sentence, the author's tag cut.
fn units(q: &Value) -> Vec<String> {
    let mut units = vec![strip_options_checked(header(q))];
    let text = strip_options_checked(question(q));
    let mut start = 0;
    for gap in pattern!(r"[.;?!]\s+").find_iter(&text) {
        units.push(text[start..gap.start() + 1].to_string());
        start = gap.end();
    }
    units.push(text[start..].to_string());
    units.into_iter().map(|u| u.trim().to_string()).filter(|u| !u.is_empty()).collect()
}

pub(crate) fn decision(asked: &Asked) -> Result<Said, String> {
    let check = "decision-gate";
    let questions = list(asked.questions);
    if questions.is_empty() || !asked.call.adopted() {
        return Ok(Said::default());
    }
    let standing: Vec<Decision> = decisions(asked)?.into_iter().filter(|d| !asked.call.excluded(check, &d.file)).collect();
    let spoken = questions.iter().map(asked_text).collect::<Vec<_>>().join(" ");
    let tagged = pattern!(r"(?i)\[options-checked:").is_match(&spoken) && {
        let docs = searchable(asked)?;
        governing(&spoken, &docs.iter().map(|d| d.doc.id.as_str()).collect()) > 0
    };
    let named: HashSet<String> = questions.iter().flat_map(|q| cited_ids(&whole(q))).collect();
    let said: Vec<(String, HashSet<String>)> = questions.iter().flat_map(units).map(|u| {
        let mine = words(&u);
        (u, mine)
    }).collect();
    let restated: Vec<&Decision> = standing.iter().filter(|d| {
        let title = words(&d.title);
        title.len() >= MIN_RESTATED_WORDS
            && !named.contains(&d.id)
            && said.iter().any(|(unit, mine)| shared(mine, &title) == title.len() && (!tagged || longest_shared_run(unit, &d.title) >= TAGGED_RUN))
    }).collect();
    if !restated.is_empty() {
        let mut lines = vec!["BLOCKED: this questionnaire restates a standing decision (KIT-T744).".to_string()];
        lines.extend(listing(&restated));
        lines.extend([
            "Act on the decision and do not ask. If the question differs from it, rewrite the question so it asks what the decision does not state.".to_string(),
            "If it only cites the decision as context for the options, name it by id in the question text (a cited decision is context, never a restatement).".to_string(),
            asked.footer(check),
        ]);
        return Ok(refused(lines));
    }
    let everything: Vec<String> = questions.iter().map(|q| {
        let mut parts = vec![asked_text(q)];
        parts.extend(options(q).iter().map(|o| format!("{} {}", label(o), description(o))));
        parts.join(" ")
    }).collect();
    let mine = words(&everything.join(" "));
    let mut related: Vec<(usize, usize, &Decision)> = standing
        .iter()
        .map(|d| (shared(&mine, &words(&d.title)), shared(&mine, &words(&format!("{} {} {}", d.title, d.summary, d.hit))), d))
        .filter(|(title, body, _)| *title >= MIN_TITLE_SHARED || *body >= MIN_BODY_SHARED)
        .collect();
    related.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let related: Vec<&Decision> = related.into_iter().take(RELATED_SHOWN).map(|r| r.2).collect();
    let context = (!related.is_empty()).then(|| {
        let mut lines = vec!["Standing decisions that share words with this questionnaire (context, not a block; if one already answers it, tell the maintainer):".to_string()];
        lines.extend(listing(&related));
        lines.join("\n")
    });
    Ok(Said { refusal: None, context })
}

/// Each pronoun for the two parties in the text's own voice, with its sentence. Quotes, code and tags are masked.
fn speaker_hits(text: &str) -> Vec<(String, String)> {
    let masked_parts = [
        pattern!(r"```(?s:.*?)(?:```|$)"),
        pattern!(r"`[^`\n]*`"),
        pattern!(r"(?m)^[ \t]*>.*$"),
        pattern!("\"[^\"\n]*\"|\u{201c}[^\u{201d}\n]*\u{201d}"),
        pattern!(r"\[[a-z][a-z-]*:[^\]\n]*\]"),
    ];
    let mut masked = text.to_string();
    for part in masked_parts {
        // Each byte becomes a space, so offsets still cut the original.
        masked = part.replace_all(&masked, |m: &regex::Captures| m[0].split('\n').map(|line| " ".repeat(line.len())).collect::<Vec<_>>().join("\n")).into_owned();
    }
    let glue = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '/';
    let pronoun = pattern!(r"I|[Yy]ou|[Yy]our|[Yy]ours|[Mm]y|[Mm]e|[Ww]e|[Oo]ur|[Uu]s");
    let ends: Vec<usize> = masked
        .char_indices()
        .filter(|(at, c)| *c == '\n' || (matches!(c, '.' | '!' | '?') && masked[at + 1..].starts_with(char::is_whitespace)))
        .map(|(at, _)| at + 1)
        .collect();
    let mut hits = Vec::new();
    for (start, word) in masked.split(|c: char| !(glue(c) || c == '-')).map(|w| (w.as_ptr() as usize - masked.as_ptr() as usize, w)) {
        let pieces = word.split('-').next().unwrap_or("");
        // A word glued to a slash, or hyphenated, is no pronoun; a hyphen with nothing after it glues nothing.
        let glued = word.len() > pieces.len() && word[pieces.len() + 1..].starts_with(glue);
        if glued || !pronoun.find(pieces).is_some_and(|m| m.len() == pieces.len()) {
            continue;
        }
        let from = ends.iter().copied().filter(|end| *end <= start).next_back().unwrap_or(0);
        let to = ends.iter().copied().find(|end| *end > start).unwrap_or(text.len());
        let sentence = text.get(from..to).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        hits.push((pieces.to_string(), sentence));
    }
    hits
}

pub(crate) fn speaker(asked: &Asked) -> Result<Said, String> {
    let check = "speaker-names";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let mut hits = Vec::new();
    for (n, q) in list(asked.questions).iter().enumerate() {
        let named = if header(q).is_empty() { String::new() } else { format!(" ({})", header(q)) };
        let place = format!("question {}{named}", n + 1);
        let mut fields = vec![(format!("the question text of {place}"), question(q))];
        for (i, option) in options(q).iter().enumerate() {
            fields.push((format!("the label of option {} of {place}", i + 1), label(option)));
            fields.push((format!("the description of option {} of {place}", i + 1), description(option)));
        }
        for (field, text) in fields {
            hits.extend(speaker_hits(text).into_iter().map(|(word, sentence)| format!("  \"{word}\" in {field}: \"{}\"", head(&sentence, SENTENCE_SHOWN_CHARS))));
        }
    }
    if hits.is_empty() {
        return Ok(Said::default());
    }
    let titled = pattern!(r"(?i)(?-u:\b)name the speakers(?-u:\b)");
    if !decisions(asked)?.iter().any(|d| d.id == SPEAKER_RULE_ID || titled.is_match(&d.title)) {
        return Ok(Said::default());
    }
    let count = hits.len();
    hits.truncate(HITS_SHOWN);
    hits.insert(0, format!("BLOCKED: this questionnaire uses \"you\", \"I\" or \"we\" for the two parties; in a questionnaire this project names them \"Chris\" and \"Claude\" ({SPEAKER_RULE_ID}, KIT-T1624)."));
    if count > HITS_SHOWN {
        hits.push(format!("  ... and {} more", count - HITS_SHOWN));
    }
    hits.extend([
        String::new(),
        "Fix: name the actor in each sentence: \"Chris runs the installer\", \"Claude runs the timing\", never \"you run\" or \"I run\"; \"Chris's".to_string(),
        "pick\" for \"your pick\", \"Claude and Chris\" for \"we\". The rule covers the question text, option labels and option descriptions; the".to_string(),
        "summary above the call and ordinary replies may use you and I. Words in double quotes and `code` are exempt.".to_string(),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(hits))
}
