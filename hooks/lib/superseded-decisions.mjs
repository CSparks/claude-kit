// superseded-decisions.mjs — which decisions another decision replaced (KIT-T1451). A decision names what it replaces in its
// `supersedes:` field or, as the store's decisions often do, in its title or summary ("... (supersedes RDG-D071)"). The
// questionnaire gates never match a replaced decision: citing it would send the maintainer back to a ruling he overturned.
// Only a whole decision is replaced: an id the text scopes to a clause, a half or a line ("GG-D109 (2)", "the pad half of
// GG-D095", "a header, recorded under GG-D073 (7)") leaves that decision in force (KIT-T1793).
//
//   supersededIds(texts)     -> Set of decision ids that some decision of `texts` (whole decision files) supersedes
//   retiredStatus(status)    -> true for a decision status that takes it out of force

import { field, frontmatterBlock } from '../../scripts/frontmatter.mjs';
import { ID_CITE_SRC } from './ids.mjs';

const RETIRED = new Set(['superseded', 'rejected', 'retired', 'reversed', 'withdrawn']);
const ID = new RegExp(ID_CITE_SRC, 'g');
const SCOPE = String.raw`(?:\d|clause|part|half|line|item|criterion)`;
const SUPERSEDES_PHRASE = new RegExp(`\\bsupersed(?:es|ing)\\s+((?:${ID_CITE_SRC})(?:\\s*(?:,|/|and|&)\\s*(?:${ID_CITE_SRC}))*)`, 'gi');
const ADJACENT_IDS = new RegExp(`(${ID_CITE_SRC})\\s+(?=${ID_CITE_SRC})`, 'g');
const SCOPE_AFTER = new RegExp(String.raw`^\s*(?:\(\s*${SCOPE}|${SCOPE}\b)`, 'i');
const WHOLE_ITEM = new RegExp(String.raw`^(${ID_CITE_SRC})(?:\s*\((?!\s*${SCOPE})[^)]*\))?$`, 'i');

export const retiredStatus = (status) => RETIRED.has(String(status || '').trim().toLowerCase());

// A field is a list of items; an item that is one id, or one id and a label in brackets, replaces that decision whole.
function wholeFieldIds(value) {
  const flat = String(value || '').replace(/\([^)]*\)/g, (p) => p.replace(/[,;/&]/g, ' ').replace(/\band\b/gi, ' '));
  return flat.replace(ADJACENT_IDS, '$1, ').split(/\s*(?:,|;|\/|&|\band\b)\s*/i).map((item) => WHOLE_ITEM.exec(item.trim())?.[1]).filter(Boolean);
}

function wholePhraseIds(value) {
  const text = String(value || '');
  const out = [];
  for (const phrase of text.matchAll(SUPERSEDES_PHRASE)) {
    const ids = phrase[1].match(ID) || [];
    if (SCOPE_AFTER.test(text.slice(phrase.index + phrase[0].length))) ids.pop();
    out.push(...ids);
  }
  return out;
}

export function supersededIds(texts) {
  const out = new Set();
  for (const text of texts) {
    const meta = frontmatterBlock(String(text).replace(/\r\n/g, '\n'));
    for (const id of wholeFieldIds(field(meta, 'supersedes'))) out.add(id);
    for (const key of ['title', 'summary']) {
      for (const id of wholePhraseIds(field(meta, key))) out.add(id);
    }
  }
  return out;
}
