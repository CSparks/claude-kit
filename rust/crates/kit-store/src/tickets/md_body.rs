//! Markdown body primitives of the store writers (scripts/md-body.mjs): the History timestamp, appending under a
//! `## Section` and locating a section's lines.

use kit_base::jstext;

use super::js_text::{iso_string, lines_with_offsets};

/// `2026-06-10 13:42`, in UTC.
pub fn stamp(now_ms: i64) -> String {
    let iso = iso_string(now_ms);
    format!("{} {}", &iso[..10], &iso[11..16])
}

fn trim_end(text: &str) -> &str {
    text.trim_end_matches(jstext::is_space)
}

fn heading_at(body: &str, heading: &str) -> Option<usize> {
    body.find(&format!("{heading}\n")).or_else(|| body.find(heading))
}

fn next_section(body: &str, from: usize) -> Option<usize> {
    body[from..].find("\n## ").map(|at| from + at)
}

/// Appends `line` under `## <heading>`, creating the section at the end when it is absent.
pub fn append_under_section(body: &str, heading: &str, line: &str) -> String {
    let h = format!("## {heading}");
    let Some(at) = heading_at(body, &h) else {
        return format!("{}\n\n{h}\n{line}\n", trim_end(body));
    };
    let after = next_section(body, at + h.len());
    let section = trim_end(&body[at..after.unwrap_or(body.len())]);
    format!("{}{section}\n{line}\n{}", &body[..at], after.map_or("", |end| &body[end..]))
}

/// Appends `text` as its own paragraph under `## <heading>`.
pub fn append_paragraph(body: &str, heading: &str, text: &str) -> String {
    let h = format!("## {heading}");
    let held = heading_at(body, &h).is_some_and(|at| {
        let end = next_section(body, at + h.len()).unwrap_or(body.len());
        !jstext::trim(&body[at + h.len()..end]).is_empty()
    });
    if held {
        append_under_section(body, heading, &format!("\n{text}"))
    } else {
        append_under_section(body, heading, text)
    }
}

/// `(region, tail)`: the tail starts at the last `## History` heading, "" when there is none.
pub fn split_history(body: &str) -> (&str, &str) {
    let last = lines_with_offsets(body)
        .filter(|(_, line)| line.strip_prefix("## History").is_some_and(|rest| rest.chars().all(|c| c == ' ' || c == '\t')))
        .last();
    body.split_at(last.map_or(body.len(), |(at, _)| at))
}

/// The `[start, end)` lines of `## <heading>`, the heading line excluded.
pub fn section_range(lines: &[&str], heading: &str) -> Option<(usize, usize)> {
    let head = format!("## {heading}");
    let start = lines.iter().position(|line| jstext::trim(line) == head)? + 1;
    let end = lines[start..].iter().position(|line| line.starts_with("## ")).map_or(lines.len(), |at| start + at);
    Some((start, end))
}

/// The body with the content of `## <heading>` replaced; `None` when the section is absent.
pub fn replace_section(body: &str, heading: &str, text: &str) -> Option<String> {
    let lines: Vec<&str> = body.split('\n').collect();
    let (start, end) = section_range(&lines, heading)?;
    let mut out = lines[..start].to_vec();
    out.extend(trim_end(text).split('\n'));
    out.push("");
    if end < lines.len() {
        out.extend(&lines[end..]);
    }
    Some(out.join("\n"))
}
