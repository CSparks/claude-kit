// handoff-lists — a ticket's text without the file lists of its Handoff notes (KIT-T1815). A Handoff note in `## Notes` names the
// files a writer changed, which says nothing about where a bug is; open-bugs-reaching reads the text without them. A sentence of
// a Handoff that states a cause ("Cause: ...", "the fault is in ...", "caused by ...") is kept, and every other part of the
// ticket (title, description, acceptance criteria, `files:`, ordinary Notes) is left as written.
//
//   withoutHandoffLists(text) -> the ticket text with each Handoff note of `## Notes` cut down to its cause sentences
//
// A Handoff note is its head line (`Handoff ...`, `## Handoff ...`, `**Handoff ...`) and the indented, list or labelled
// (Jobs, State, Next, Files) lines straight under it, up to a blank line or any other line.

const NOTES = /^## Notes[ \t]*$/m;
const NEXT_SECTION = /^## (?!Handoff\b)/im;
const HEAD = /^[ \t]*(?:#{1,6}[ \t]*|\*\*)?Handoff\b/i;
const CONTINUATION = /^(?:[ \t]+\S|[-*•][ \t]|\d+[.)][ \t]|\**(?:Jobs|State|Next|Files)\**[ \t]*:)/i;
const CAUSE = /\b(?:root[ -]cause|cause)[ \t]*[:=—–-]|\bcaused by\b|\bthe (?:fault|bug|defect|problem|crash|error) (?:is|lies|sits|was|comes from) (?:in|at|from)\b|\b(?:fault|bug|defect) (?:is )?in\b/i;
const SENTENCE_END = /(?<=[.;])\s+|\n/;

const causes = (block) => block.split(SENTENCE_END).filter((s) => CAUSE.test(s));

function cutHandoffs(lines) {
  const out = [];
  for (let i = 0; i < lines.length; i += 1) {
    if (!HEAD.test(lines[i])) { out.push(lines[i]); continue; }
    const block = [lines[i]];
    while (i + 1 < lines.length && !HEAD.test(lines[i + 1]) && CONTINUATION.test(lines[i + 1])) block.push(lines[++i]);
    out.push(...causes(block.join('\n')));
  }
  return out;
}

export function withoutHandoffLists(text) {
  const start = NOTES.exec(text);
  if (!start) return text;
  const from = start.index + start[0].length;
  const rest = text.slice(from);
  const end = NEXT_SECTION.exec(rest);
  const notes = end ? rest.slice(0, end.index) : rest;
  return `${text.slice(0, from)}${cutHandoffs(notes.split('\n')).join('\n')}\n${end ? rest.slice(end.index) : ''}`;
}
