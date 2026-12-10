// Splits a ticket's Notes into entries. A new entry starts at each non-blank line that is not a continuation
// (list item, indented line, quote, heading or code fence); blank lines end an entry. An entry that opens with
// `Name 2026-11-13 (aside): ` gets that opening split off as its label. Authored as .mjs (with noteEntries.d.ts) so a node
// test imports the same code the page runs.

const CONTINUES = /^(\s*([-*+]|\d+[.)])\s|\s{2,}\S|>|#{1,6}\s|```)/;
const LABEL = /^([A-Za-z][\w .-]{0,40}? \d{4}-\d{2}-\d{2}(?: \d{2}:\d{2})?(?: \([^)]*\))?):\s+/;

export function noteEntries(notes) {
  const entries = [];
  let current = null;
  let fenced = false;
  for (const line of String(notes || '').split('\n')) {
    if (line.trim().startsWith('```')) fenced = !fenced;
    if (!fenced && line.trim() === '') { current = null; continue; }
    if (current && (fenced || CONTINUES.test(line))) { current.body += `\n${line}`; continue; }
    current = { label: '', body: line };
    entries.push(current);
  }
  for (const e of entries) {
    const m = LABEL.exec(e.body);
    if (m) { e.label = m[1]; e.body = e.body.slice(m[0].length); }
  }
  return entries;
}
