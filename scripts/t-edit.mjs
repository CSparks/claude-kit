// `t edit <id> --section Description|Plan|Notes|Body --file <path>` — replace one `## Section` of an item with the
// text of a file (KIT-T725, KIT-D120). `Body` is everything between the frontmatter and `## History`: the one section a
// decision, question or note has, and the whole text of a reformat (md-apply.mjs, KIT-D188). Every other section and the
// frontmatter stay byte for byte; a History `(edit)` line records the change. The write is a single file write, so a
// failed read or a missing section leaves the item untouched. A decision body that brings in an answer rejecting its question is
// refused (decision-rejected-answer.mjs); a reformat of a body that already quotes one is not.
//
//   editSection(root, id, section, text)    -> { id, section, path }
//   editSectionIn(aiDir, id, section, text) -> the same, for a store whose .ai folder is not <root>/.ai

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { rejectedAnswerProblem } from './decision-rejected-answer.mjs';
import { fileForId } from './id-utils.mjs';
import { splitFrontmatter } from './frontmatter.mjs';
import { appendUnderSection, replaceSection, splitHistory, stamp } from './md-body.mjs';

export const EDITABLE_SECTIONS = ['Description', 'Plan', 'Notes', 'Body'];
const BODY = 'Body';
const DEFAULT_LEAD = '\n\n';
const DECISION_ID = /-D\d+$/;

function replaceBody(rest, text) {
  const { tail } = splitHistory(rest);
  const crlf = rest.includes('\r\n');
  const lead = rest.match(/^\s*/)[0] || DEFAULT_LEAD;
  const body = `${lead}${String(text).trim()}\n${tail ? `\n${tail}` : ''}`;
  return crlf ? body.replace(/\r?\n/g, '\r\n') : body;
}

export function editSectionIn(aiDir, id, section, text) {
  const heading = EDITABLE_SECTIONS.find((s) => s.toLowerCase() === String(section || '').toLowerCase());
  if (!heading) throw new Error(`t edit: --section is one of ${EDITABLE_SECTIONS.join(' | ')} (got '${section ?? ''}')`);
  if (!String(text ?? '').trim()) throw new Error('t edit: the --file draft is empty — nothing to replace the section with');
  const rel = fileForId(aiDir, id);
  if (!rel) throw new Error(`t edit: unknown id '${id}' — no item in ${aiDir} carries it`);
  const path = join(aiDir, rel);
  const parts = splitFrontmatter(readFileSync(path, 'utf8'));
  if (!parts) throw new Error(`t edit: ${id} has no frontmatter block`);
  const rejected = heading === BODY && DECISION_ID.test(id) && !rejectedAnswerProblem(parts.rest) && rejectedAnswerProblem(text);
  if (rejected) throw new Error(`t edit: ${rejected}`);
  const replaced = heading === BODY ? replaceBody(parts.rest, text) : replaceSection(parts.rest, heading, text);
  if (replaced === null) throw new Error(`t edit: ${id} has no ## ${heading} section to replace`);
  const body = appendUnderSection(replaced, 'History', `- [${stamp()}] (edit) ${heading} replaced`);
  writeFileSync(path, parts.open + parts.fm + parts.close + body);
  return { id, section: heading, path };
}

export const editSection = (root, id, section, text) => editSectionIn(join(root, '.ai'), id, section, text);
