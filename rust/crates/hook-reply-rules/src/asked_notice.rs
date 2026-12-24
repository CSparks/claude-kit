//! The text a hook shows the answering session about recorded questions (hooks/lib/asked-notice.mjs).

use kit_base::jstext;

use crate::js::{first_units, pattern, squash, units_len};

const SHOWN: usize = 3;
const WORDS_SHOWN: usize = 200;
const QUESTION_SHOWN: usize = 60;
const ANSWER_SHOWN: usize = 160;
const ANSWERS_OPENING: &str = "Answers since your last message: ";

/// What a notice reads of one recorded question.
#[derive(Clone, Copy, Debug)]
pub struct AskedRecord<'a> {
    pub id: &'a str,
    pub words: &'a str,
    pub project: &'a str,
    /// The text of the newest answer, "" without one; only the answers line reads it.
    pub answer: &'a str,
}

fn flat(text: &str, max: usize) -> String {
    let flat = squash(text);
    if units_len(&flat) <= max {
        return flat;
    }
    let cut = first_units(&flat, max - 1);
    format!("{}…", cut.trim_end_matches(jstext::is_space))
}

pub fn answer_command(id: &str) -> String {
    format!("asked answer {id} \"<the answer in plain words, a few sentences>\"")
}

pub fn dismiss_command(id: &str) -> String {
    format!("asked dismiss {id} \"<why this is not a question>\"")
}

fn entry(record: &AskedRecord) -> String {
    format!(
        "  \"{}\"\n    answer:  {}\n    or, if it is not a question:  {}",
        first_units(record.words, WORDS_SHOWN),
        answer_command(record.id),
        dismiss_command(record.id)
    )
}

/// The lead line, one entry per shown record, and how many more there are.
fn listed(lead: String, records: &[AskedRecord]) -> String {
    let mut lines = vec![lead];
    lines.extend(records.iter().take(SHOWN).map(entry));
    let more = if records.len() > SHOWN { format!("\n  (+{} more: asked list)", records.len() - SHOWN) } else { String::new() };
    lines.join("\n") + &more
}

/// Context for the session right after the questions were recorded.
pub fn recorded_notice(records: &[AskedRecord]) -> String {
    let (noun, each) = if records.len() == 1 { ("question was", "it") } else { ("questions were", "each") };
    let lead = format!(
        "[asked] Chris's {noun} recorded word for word on his question page. Answer {each} in your reply, then attach the answer so it outlives the scrollback:"
    );
    listed(lead, records)
}

/// The line a reply opens with to pass on answers not yet seen.
pub fn answers_line(records: &[AskedRecord], page: &str) -> String {
    let shown: Vec<String> = records
        .iter()
        .take(SHOWN)
        .map(|r| format!("\"{}\" ({}): {}", flat(r.words, QUESTION_SHOWN), r.project, flat(r.answer, ANSWER_SHOWN)))
        .collect();
    let more = if records.len() > SHOWN { format!(" | +{} more", records.len() - SHOWN) } else { String::new() };
    format!("{ANSWERS_OPENING}{}{more}. All answers: {page}", shown.join(" | "))
}

/// Whether `line` is one `answers_line` built.
pub fn is_answers_line(line: &str) -> bool {
    let line = jstext::trim(line);
    line.starts_with(ANSWERS_OPENING) && pattern!(r"\. All answers: \S+$").is_match(line)
}

pub fn answers_notice(records: &[AskedRecord], page: &str) -> String {
    let lead = if records.len() == 1 { "An answer" } else { "Answers" };
    format!(
        "[asked] {lead} to Chris's earlier questions came in that he has not seen. Begin your reply with this line, unchanged, on a line of its own, then carry on with his message:\n{}",
        answers_line(records, page)
    )
}

pub fn address_notice(url: &str) -> String {
    format!(
        "[asked] Chris has not yet been told where his questions and their answers are kept. Say this once, in plain words, on a line of its own at the start of your reply:\nYour questions and their answers are listed live at {url} (the kit web UI, on this machine only)."
    )
}

/// The Stop block text for questions still unanswered.
pub fn pending_notice(records: &[AskedRecord]) -> String {
    let plural = if records.len() == 1 { "" } else { "s" };
    let lead = format!(
        "Unanswered question{plural} from Chris, recorded on his question page with no answer attached (KIT-T1821). He reads answers there, not in the scrollback. Attach each answer, short and in plain words, then finish:"
    );
    listed(lead, records)
}
