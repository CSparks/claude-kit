//! The acceptance criteria of an item's body: tick, untick and add one, each with its History line (scripts/criteria.mjs).
//! Only the `## Acceptance Criteria` section counts; a box under another heading is no criterion.

use kit_base::jstext::trim;
use kit_store::js::DOT;
use kit_store::tickets::md_body::{append_under_section, section_range, stamp};
use regex::Regex;
use std::sync::LazyLock;

use crate::pattern::pattern;

const HEADING: &str = "Acceptance Criteria";

static BOX: LazyLock<Regex> = LazyLock::new(|| kit_store::js::regex(&format!(r"^(\s*-\s*\[)([ xX])(\]\s*)({DOT}*)$")));

struct Criterion {
    line: usize,
    open: String,
    close: String,
    text: String,
    is_checked: bool,
    /// The line's own ending beside the line feed.
    end: &'static str,
}

/// A changed body, and the criterion the change was about.
pub struct Changed {
    pub body: String,
    pub criterion: String,
}

fn scan(lines: &[&str]) -> Vec<Criterion> {
    let (start, end) = section_range(lines, HEADING).unwrap_or_default();
    let read = |(at, line): (usize, &&str)| {
        let (text, end) = line.strip_suffix('\r').map_or((*line, ""), |text| (text, "\r"));
        let found = BOX.captures(text)?;
        Some(Criterion { line: at, open: found[1].to_string(), close: found[3].to_string(), text: trim(&found[4]).to_string(), is_checked: &found[2] != " ", end })
    };
    lines.iter().enumerate().take(end).skip(start).filter_map(read).collect()
}

/// Every criterion of the body and whether it is checked, in the order an ordinal counts.
pub fn listed(body: &str) -> Vec<(String, bool)> {
    scan(&body.split('\n').collect::<Vec<_>>()).into_iter().map(|one| (one.text, one.is_checked)).collect()
}

impl Criterion {
    fn line(&self, mark: char, text: &str) -> String {
        let gap = if text.is_empty() { "" } else { " " };
        format!("{}{mark}{}{gap}{text}{}", self.open, self.close.trim_end_matches(kit_base::jstext::is_space), self.end)
    }
}

/// `selector` is the criterion's place among all of them, from 1, or words only one of those that can change holds.
fn chosen<'a>(all: &'a [Criterion], selector: &str, want_checked: bool, id: &str) -> Result<&'a Criterion, String> {
    let what = if want_checked { "checked" } else { "open" };
    if pattern!(r"^\d+$").is_match(selector) {
        let n: usize = selector.parse().unwrap_or(usize::MAX);
        let Some(one) = n.checked_sub(1).and_then(|at| all.get(at)) else {
            return Err(format!("{id}: ordinal {n} out of range (1..{} criteria)", all.len()));
        };
        if one.is_checked != want_checked {
            let is = if want_checked { "open" } else { "checked" };
            return Err(format!("{id}: criterion {n} \"{}\" is already {is}; ordinals count every criterion, checked or not", one.text));
        }
        return Ok(one);
    }
    let pool: Vec<&Criterion> = all.iter().filter(|one| one.is_checked == want_checked).collect();
    if pool.is_empty() {
        return Err(format!("{id}: no {what} acceptance criteria"));
    }
    let needle = selector.to_lowercase();
    let hits: Vec<&Criterion> = pool.into_iter().filter(|one| one.text.to_lowercase().contains(&needle)).collect();
    match hits.as_slice() {
        [] => Err(format!("{id}: no {what} criterion matches \"{selector}\"")),
        [one] => Ok(one),
        _ => Err(format!("{id}: \"{selector}\" matches {} criteria — use an ordinal", hits.len())),
    }
}

fn logged(body: &str, said: &str, now_ms: i64) -> String {
    append_under_section(body, "History", &format!("- [{}] (comment) {said}", stamp(now_ms)))
}

/// Checks or unchecks the criterion `selector` names; `note` takes its place in the History line.
pub fn set(body: &str, selector: &str, checked: bool, note: Option<&str>, id: &str, now_ms: i64) -> Result<Changed, String> {
    let mut lines: Vec<&str> = body.split('\n').collect();
    let all = scan(&lines);
    if all.is_empty() {
        return Err(format!("{id}: no acceptance criteria to {}", if checked { "tick" } else { "untick" }));
    }
    let one = chosen(&all, selector, !checked, id)?;
    let line = one.line(if checked { 'x' } else { ' ' }, &one.text);
    lines[one.line] = &line;
    let said = format!("{}: {}", if checked { "ticked" } else { "unticked" }, note.unwrap_or(&one.text));
    Ok(Changed { body: logged(&lines.join("\n"), &said, now_ms), criterion: one.text.clone() })
}

/// Adds a criterion. The first one takes the empty box a new ticket starts with.
pub fn add(body: &str, text: &str, id: &str, now_ms: i64) -> Result<Changed, String> {
    let criterion = trim(text);
    if criterion.is_empty() {
        return Err(format!("{id}: a criterion needs non-empty text"));
    }
    if criterion.contains(['\r', '\n']) {
        return Err(format!("{id}: a criterion is a single line — no newlines"));
    }
    let mut lines: Vec<&str> = body.split('\n').collect();
    let blank = scan(&lines).into_iter().find(|one| !one.is_checked && one.text.is_empty());
    let with = match &blank {
        Some(one) => {
            let line = one.line(' ', criterion);
            lines[one.line] = &line;
            lines.join("\n")
        }
        None => append_under_section(body, HEADING, &format!("- [ ] {criterion}")),
    };
    Ok(Changed { body: logged(&with, &format!("criterion added: {criterion}"), now_ms), criterion: criterion.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "\n## Acceptance Criteria\n<!-- hint -->\n- [ ]\n- [x] done\r\n- [ ] reads the file\n\n## Plan\n- [ ] no criterion\n\n## History\n- [x] (created)\n";

    #[test]
    fn a_box_changes_in_its_own_line_and_is_logged() {
        let done = set(BODY, "READS", true, None, "K-T1", 0).unwrap();
        assert!(done.body.contains("- [x] reads the file\n") && done.body.ends_with("- [1970-01-01 00:00] (comment) ticked: reads the file\n"), "{}", done.body);
        let undone = set(BODY, "2", false, Some("why"), "K-T1", 0).unwrap();
        assert!(undone.body.contains("- [ ] done\r\n") && undone.body.ends_with("(comment) unticked: why\n"));
        for (selector, said) in [("2", "is already checked"), ("4", "out of range (1..3 criteria)"), ("zzz", "no open criterion matches")] {
            assert!(set(BODY, selector, true, None, "K-T1", 0).is_err_and(|why| why.contains(said)), "{selector}");
        }
    }

    #[test]
    fn the_first_criterion_takes_the_empty_box() {
        let one = add(BODY, " new one ", "K-T1", 0).unwrap();
        assert!(one.body.contains("<!-- hint -->\n- [ ] new one\n- [x] done"), "{}", one.body);
        let two = add(&one.body, "second", "K-T1", 0).unwrap();
        assert!(two.body.contains("- [ ] reads the file\n- [ ] second\n\n## Plan"), "{}", two.body);
    }
}
