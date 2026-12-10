// md-measure — how much of a store item body is a wall of text (KIT-D188). Pure: takes the body region (md-store.readRegion).
//
//   measureBody(region) -> { chars, longestParagraph, paragraphs, headings, listItems, labelLines, structured, wall, reasons }
//
// A paragraph is a blank-line-separated block of prose, a list item counting as its own paragraph. The standard section headings
// (`## Description`, `## Acceptance Criteria`, `## Plan`, `## Notes`) only divide the body into sections; fenced code, HTML comments
// and table rows are not prose. A wall is a body with a paragraph over PARAGRAPH_WALL characters, or a section over
// SECTION_WALL characters that has no blank line, no list and no heading in it.

export const PARAGRAPH_WALL = 600;
export const SECTION_WALL = 800;

const STANDARD = new Set(['Description', 'Acceptance Criteria', 'Plan', 'Notes']);
const SECTION_LINE = /^## (.+?)\s*$/;
const HEADING_LINE = /^\s{0,3}#{1,6}\s+\S/;
const LIST_LINE = /^\s*(?:[-*+]|\d+[.)])\s+/;
const LABEL_LINE = /^\s*(?:(?:[-*+]|\d+[.)])\s+)?\*\*[^*\n]+:\*\*/;
const FENCE_LINE = /^\s*```/;
const TABLE_LINE = /^\s*\|/;
const COMMENT = /<!--[\s\S]*?-->/g;

function sectionsOf(region) {
  const sections = [{ lines: [] }];
  for (const line of region.replace(COMMENT, '').replace(/\r/g, '').split('\n')) {
    const heading = SECTION_LINE.exec(line);
    if (heading && STANDARD.has(heading[1])) sections.push({ lines: [] });
    else sections[sections.length - 1].lines.push(line);
  }
  return sections;
}

function measureSection(lines) {
  const found = { blocks: [], headings: 0, listItems: 0, labelLines: 0, hasBlank: false };
  let block = null;
  let fenced = false;
  let seenContent = false;
  let blankSeen = false;
  const close = () => { if (block !== null) found.blocks.push(block); block = null; };
  for (const line of lines) {
    if (FENCE_LINE.test(line)) { fenced = !fenced; close(); continue; }
    if (fenced || TABLE_LINE.test(line)) continue;
    if (line.trim() === '') {
      close();
      blankSeen = seenContent;
      continue;
    }
    if (HEADING_LINE.test(line)) { close(); found.headings += 1; continue; }
    if (blankSeen) found.hasBlank = true;
    blankSeen = false;
    seenContent = true;
    const item = LIST_LINE.test(line);
    if (item) found.listItems += 1;
    if (LABEL_LINE.test(line)) found.labelLines += 1;
    if (item) close();
    block = `${block ?? ''} ${line.replace(LIST_LINE, '')}`.replace(/\s+/g, ' ').trim();
  }
  close();
  return found;
}

export function measureBody(region) {
  const sections = sectionsOf(region).map((s) => measureSection(s.lines));
  const lengths = sections.flatMap((s) => s.blocks.map((b) => b.length));
  const total = (key) => sections.reduce((n, s) => n + s[key], 0);
  const reasons = [];
  const longestParagraph = Math.max(0, ...lengths);
  if (longestParagraph > PARAGRAPH_WALL) reasons.push(`a paragraph of ${longestParagraph} characters (over ${PARAGRAPH_WALL})`);
  for (const s of sections) {
    const chars = s.blocks.reduce((n, b) => n + b.length, 0);
    if (chars > SECTION_WALL && !s.hasBlank && s.listItems === 0 && s.headings === 0) reasons.push(`${chars} characters with no blank line (over ${SECTION_WALL})`);
  }
  const paragraphs = lengths.length;
  const headings = total('headings');
  const listItems = total('listItems');
  const labelLines = total('labelLines');
  return {
    chars: lengths.reduce((n, l) => n + l, 0), longestParagraph, paragraphs, headings, listItems, labelLines,
    structured: headings > 0 || listItems > 0 || labelLines > 1 || sections.some((s) => s.hasBlank),
    wall: reasons.length > 0, reasons,
  };
}
