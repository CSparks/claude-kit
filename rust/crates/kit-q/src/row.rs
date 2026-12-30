//! The rows of an answer and how they are printed (scripts/q-print.mjs).

use serde_json::{Map, Value};

/// One line of an answer: named cells in order. The first cell, `loc`, is empty for a note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    cells: Vec<(&'static str, String)>,
    /// The cells without a value.
    missing: Vec<&'static str>,
    /// The note of a search that read files off the disk.
    pub scanned: bool,
    /// The answer is partial or refused, so no advice about an empty answer follows.
    pub stopped: bool,
}

const LOC: &str = "loc";
const TEXT: &str = "text";
const NO_RESULTS: &str = "(no results)";

impl Row {
    pub fn new(cells: Vec<(&'static str, String)>) -> Row {
        Row { cells, ..Row::default() }
    }

    /// A row in which a cell may be missing: printed as nothing in a line, as `null` in JSON.
    pub fn nullable(cells: Vec<(&'static str, Option<String>)>) -> Row {
        let missing = cells.iter().filter(|(_, value)| value.is_none()).map(|(name, _)| *name).collect();
        Row { missing, ..Row::new(cells.into_iter().map(|(name, value)| (name, value.unwrap_or_default())).collect()) }
    }

    pub fn hit(loc: impl Into<String>, text: impl Into<String>) -> Row {
        Row::new(vec![(LOC, loc.into()), (TEXT, text.into())])
    }

    pub fn note(text: impl Into<String>) -> Row {
        Row::hit("", text)
    }

    pub fn stopped(text: impl Into<String>) -> Row {
        Row { stopped: true, ..Row::note(text) }
    }

    pub fn scanned(text: impl Into<String>) -> Row {
        Row { scanned: true, ..Row::note(text) }
    }

    fn cell(&self, name: &str) -> Option<&str> {
        self.cells.iter().find(|(key, _)| *key == name).map(|(_, value)| value.as_str())
    }

    pub fn loc(&self) -> &str {
        self.cell(LOC).unwrap_or_default()
    }

    /// True for a place left empty. A row that has no such cell, a work item, is no note.
    pub fn is_note(&self) -> bool {
        self.cell(LOC) == Some("")
    }

    pub fn with(mut self, name: &str, change: impl FnOnce(&str) -> String) -> Row {
        if let Some((_, value)) = self.cells.iter_mut().find(|(key, _)| *key == name) {
            *value = change(value);
        }
        self
    }

    /// The row with its place changed; a note stays as it is.
    pub fn moved(self, change: impl FnOnce(&str) -> String) -> Row {
        if self.is_note() { self } else { self.with(LOC, change) }
    }

    pub fn retold(self, change: impl FnOnce(&str) -> String) -> Row {
        self.with(TEXT, change)
    }

    fn line(&self) -> String {
        self.cells.iter().map(|(_, value)| value.as_str()).collect::<Vec<_>>().join("  ")
    }

    fn json(&self) -> Value {
        let value_of = |name: &str, value: &str| if self.missing.contains(&name) { Value::Null } else { Value::from(value) };
        Value::Object(self.cells.iter().map(|(name, value)| (name.to_string(), value_of(name, value))).collect::<Map<_, _>>())
    }
}

/// The whole output of an answer. One that holds only notes found nothing, and says so first.
pub fn printed(rows: &[Row], json: bool) -> String {
    if json {
        let all = Value::Array(rows.iter().map(Row::json).collect());
        return format!("{}\n", serde_json::to_string_pretty(&all).unwrap_or_default());
    }
    let found_nothing = rows.iter().all(|row| row.is_note() && !row.cell(TEXT).unwrap_or_default().starts_with("(no results"));
    let opening = found_nothing.then(|| NO_RESULTS.to_string());
    opening.into_iter().chain(rows.iter().map(Row::line)).map(|line| line + "\n").collect()
}

/// The output of an answer made of whole lines.
pub fn printed_lines(lines: &[String], json: bool) -> String {
    if json {
        return format!("{}\n", serde_json::to_string_pretty(lines).unwrap_or_default());
    }
    lines.iter().map(|line| format!("{line}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_of_notes_alone_says_that_nothing_was_found() {
        assert_eq!(printed(&[], false), "(no results)\n");
        assert_eq!(printed(&[Row::note("why")], false), "(no results)\n  why\n");
        assert_eq!(printed(&[Row::note("(no results: x)")], false), "  (no results: x)\n");
        assert_eq!(printed(&[Row::note("a"), Row::hit("f:1", "b")], false), "  a\nf:1  b\n");
    }

    #[test]
    fn a_work_item_is_no_note_and_may_lack_a_cell() {
        let item = [Row::nullable(vec![("id", Some("A-D1".to_string())), ("type", None), ("title", Some("t".to_string()))])];
        assert_eq!(printed(&item, false), "A-D1    t\n");
        assert_eq!(printed(&item, true), "[\n  {\n    \"id\": \"A-D1\",\n    \"type\": null,\n    \"title\": \"t\"\n  }\n]\n");
    }

    #[test]
    fn json_is_printed_as_json_stringify_prints_it() {
        assert_eq!(printed(&[], true), "[]\n");
        assert_eq!(printed(&[Row::hit("f", "a\"b")], true), "[\n  {\n    \"loc\": \"f\",\n    \"text\": \"a\\\"b\"\n  }\n]\n");
    }
}
