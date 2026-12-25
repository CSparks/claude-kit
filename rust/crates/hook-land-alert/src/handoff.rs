//! A ticket's text without the file lists of its Handoff notes (hooks/lib/handoff-lists.mjs): a list of files a
//! writer changed says nothing about where a bug is; a sentence stating a cause does.

use regex::Regex;

const HEAD: &str = r"(?i)^[ \t]*(?:#{1,6}[ \t]*|\*\*)?Handoff(?-u:\b)";
const CONTINUATION: &str = r"(?i)^(?:[ \t]+\S|[-*•][ \t]|[0-9]+[.)][ \t]|\**(?:Jobs|State|Next|Files)\**[ \t]*:)";
const CAUSE: &str = r"(?i)(?-u:\b)(?:root[ -]cause|cause)[ \t]*[:=—–-]|(?-u:\b)caused by(?-u:\b)|(?-u:\b)the (?:fault|bug|defect|problem|crash|error) (?:is|lies|sits|was|comes from) (?:in|at|from)(?-u:\b)|(?-u:\b)(?:fault|bug|defect) (?:is )?in(?-u:\b)";

/// The sentences of a note: a stop or semicolon followed by space ends one, and so does a line end.
fn sentences(block: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for line in block.split('\n') {
        let mut start = 0;
        let mut after_stop = false;
        for (at, c) in line.char_indices() {
            if after_stop && c.is_whitespace() {
                found.push(&line[start..at]);
                start = at + c.len_utf8();
            }
            after_stop = matches!(c, '.' | ';');
        }
        found.push(&line[start..]);
    }
    found
}

pub fn without_handoff_lists(text: &str) -> String {
    let (Ok(notes), Ok(head), Ok(continuation), Ok(cause)) = (Regex::new(r"(?mR)^## Notes[ \t]*$"), Regex::new(HEAD), Regex::new(CONTINUATION), Regex::new(CAUSE)) else {
        return text.to_string();
    };
    let Some(start) = notes.find(text) else { return text.to_string() };
    let rest = &text[start.end()..];
    let heading = |line: &str| line.len() > 3 && line.starts_with("## ") && !head.is_match(line);
    let mut end = rest.len();
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if at > 0 && heading(line) {
            end = at;
            break;
        }
        at += line.len();
    }
    let lines: Vec<&str> = rest[..end].split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut kept: Vec<&str> = Vec::new();
    let mut i = 0;
    let mut blocks: Vec<String> = Vec::new();
    while i < lines.len() {
        if !head.is_match(lines[i]) {
            blocks.push(lines[i].to_string());
            i += 1;
            continue;
        }
        let mut block = vec![lines[i]];
        while i + 1 < lines.len() && !head.is_match(lines[i + 1]) && continuation.is_match(lines[i + 1]) {
            i += 1;
            block.push(lines[i]);
        }
        let block = block.join("\n");
        blocks.extend(sentences(&block).into_iter().filter(|s| cause.is_match(s)).map(str::to_string));
        i += 1;
    }
    kept.extend(blocks.iter().map(String::as_str));
    format!("{}{}\n{}", &text[..start.end()], kept.join("\n"), &rest[end..])
}

#[cfg(test)]
mod tests {
    use super::without_handoff_lists;

    #[test]
    fn a_handoff_keeps_only_its_cause() {
        let text = "a\n## Notes\nHandoff: wrote things. The fault is in src/a.rs.\n  Files: src/b.rs\nplain src/c.rs\n## History\nx\n";
        let cut = without_handoff_lists(text);
        assert!(cut.contains("src/a.rs") && cut.contains("src/c.rs") && cut.contains("## History"), "{cut}");
        assert!(!cut.contains("src/b.rs"), "{cut}");
    }
}
