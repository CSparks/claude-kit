//! What is wrong with the closing reply of a turn (hooks/lib/closing-reply.mjs). Problems refuse the reply once;
//! overages only nudge. Fenced code is not counted. A limit of `stop_rules_config::NO_LIMIT` is never over.

use std::collections::HashSet;

use kit_base::jstext;

use crate::asked_notice::is_answers_line;
use crate::js::{first_units, pattern, squash, units_len};
use crate::prose_ask::fences_removed;
use crate::stop_rules_config::{ClosingLimits, NO_LIMIT};

const STOPWORDS: &str = "that this with from what when where which while have does into your there their about would could should them they then than were been being just like also only some more most very much many such here what's it's why how who whom whose";
const STEM: usize = 4;
const SHOWN_QUESTION_CHARS: usize = 140;

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(jstext::is_space).filter(|w| !w.is_empty())
}

fn stems(text: &str) -> HashSet<String> {
    let plain = pattern!(r"[^a-z0-9\s']").replace_all(&text.to_lowercase(), " ").into_owned();
    words_of(&plain)
        .filter(|w| units_len(w) >= STEM && !STOPWORDS.split(' ').any(|s| s == *w))
        .map(|w| first_units(w, STEM))
        .collect()
}

/// True for a message that asks for a long reply, or a turn opened with a slash command.
pub fn expand_asked(last_user: &str) -> bool {
    pattern!(r"(?i)\b(?:expand|elaborate|more details?|in detail|in full|full (?:list|report|details?|version|story)|walk me through|longer version|explain (?:fully|everything)|rollup|standup|list (?:all|every(?:thing)?)|report on)\b")
        .is_match(last_user)
        || pattern!(r"(?i)<command-name>\s*/?[\w:-]+\s*</command-name>|^\s*/[a-z][\w:-]*(?:\s|$)").is_match(last_user)
}

fn plain_line(line: &str) -> String {
    jstext::trim(&pattern!(r"^[\s#>*_\-•]+|[*_`]").replace_all(line, "")).to_string()
}

/// The answers line a hook orders first is not the answer: the line under it is.
fn answers_first(reply: &str, last_user: &str) -> bool {
    let unfenced = fences_removed(reply);
    let lines: Vec<&str> = unfenced.split('\n').filter(|l| !plain_line(l).is_empty()).collect();
    let announced = lines.first().is_some_and(|line| is_answers_line(line));
    let first = lines.get(usize::from(announced)).map(|l| plain_line(l)).unwrap_or_default();
    if first.is_empty() {
        return !announced;
    }
    let answer_lead = pattern!(
        r"(?i)^(?:yes|yep|yeah|no|nope|not|none|nothing|neither|both|done|fixed|because|correct|right|wrong|true|false|never|always|partly|partially|mostly|almost|nearly|maybe|probably|honestly|unclear|unknown|i (?:don'?t|do not) know|you'?re right|you are right|there (?:is|was|are|were)|one|\d)\b"
    );
    let question = stems(last_user);
    answer_lead.is_match(&first) || stems(&first).iter().any(|stem| question.contains(stem))
}

/// Each refuses the reply once: headings, or a first line that does not answer his question.
pub fn closing_problems(reply: &str, last_user: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if pattern!(r"(?m)^\s*#{1,6}\s+\S|^\s*\*\*[^*\n]{2,80}\*\*:?\s*$").is_match(&fences_removed(reply)) {
        problems.push("sectioned with headings".to_string());
    }
    if last_user.contains('?') && !answers_first(reply, last_user) {
        problems.push("the first line does not answer his question".to_string());
    }
    problems
}

/// Each only nudges toward concision.
pub fn length_overages(reply: &str, limits: &ClosingLimits) -> Vec<String> {
    let text = fences_removed(reply);
    let lines: Vec<&str> = text.split('\n').filter(|l| !jstext::trim(l).is_empty()).collect();
    let bullet = pattern!(r"^\s*(?:[-*•]|\d+[.)])\s+");
    let bullets: Vec<&str> = lines.iter().copied().filter(|l| bullet.is_match(l)).collect();
    let words = words_of(&text).count() as u64;
    let count = lines.len() as u64;
    let mut overages = Vec::new();
    if words > limits.words {
        overages.push(format!("{words} words, over the soft ceiling of {}", limits.words));
    }
    if count > limits.lines {
        overages.push(format!("{count} lines, over the soft ceiling of {}", limits.lines));
    }
    if bullets.len() as u64 > limits.bullets {
        overages.push(format!("a rollup of {} bullets, over {}", bullets.len(), limits.bullets));
    }
    let long = bullets.iter().filter(|b| words_of(b).count() as u64 > limits.bullet_words).count();
    if long > 0 {
        let plural = if long == 1 { "" } else { "s" };
        overages.push(format!("{long} bullet{plural} over {} words", limits.bullet_words));
    }
    overages
}

/// The lines telling the writer how to fix a refused reply.
pub fn shortening(last_user: &str) -> Vec<String> {
    let question = first_units(&squash(last_user), SHOWN_QUESTION_CHARS);
    let first = if last_user.contains('?') {
        format!("the first line answers \"{question}\" in plain words")
    } else {
        "the first line says what changed or what happens next".to_string()
    };
    vec![
        format!("Rewrite it: {first}; no headings;"),
        "commit lists, ticket words and rollups go to the ticket or a file, not here. A reply he asked to expand is exempt.".to_string(),
    ]
}

/// The line that states the shape before the reply is written.
pub fn shape_hint(limits: &ClosingLimits) -> String {
    format!(
        "Closing reply shape (KIT-T1888, KIT-D189): the first line answers what he last asked; no headings, and a bold label on its own line, \"**What changed:**\", is one, and so is one that opens a list, \"**Where each one stands:**\" over its bullets: open the list with a plain sentence, \"Where each one stands:\", in a relayed report of an agent too; about {} lines, longer only when the content needs it; commit lists, ticket words and rollups go to the ticket or a file. Dry-run the draft before sending: q gates reply --draft <file> runs every Stop check (KIT-T2020); a sentence about an agent or session must name who acts and never address him, not \"That session will tell me when the agent stops\" but \"the session reports when its agent stops\". An assumption never ends with an invitation to correct it, never \"If you meant a different repo, say which one.\": state the choice and where it is recorded, write \"Took it as the game repo; recorded in its ticket.\" (a real question goes by AskUserQuestion).",
        limits.lines
    )
}

pub fn concision_nudge(overages: &[String], limits: &ClosingLimits) -> Vec<String> {
    let ceilings: Vec<String> = [
        (limits.lines, format!("{} lines", limits.lines)),
        (limits.words, format!("{} words", limits.words)),
        (limits.bullets, format!("{} bullets of at most {} words", limits.bullets, limits.bullet_words)),
    ]
    .into_iter()
    .filter(|(limit, _)| *limit != NO_LIMIT)
    .map(|(_, ceiling)| ceiling)
    .collect();
    vec![
        format!("Concision nudge (KIT-D189, soft, not a block): {}.", overages.join("; ")),
        format!(
            "The default is a short reply: the answer first, {}, other news in one line. Keep what the reader needs even when it runs over; trim only what he does not.",
            ceilings.join(", ")
        ),
    ]
}
