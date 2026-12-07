// superseded-decisions.mjs — which decisions another decision replaced (KIT-T1451), the one rule every reader shares: the
// questionnaire store (store-docs.mjs), orient's standing list (orient/decisions.mjs) and the contract's stale-citation map
// (scripts/contract-rules/superseded-citations.mjs). A decision names what it replaces in its `supersedes:` field or, as the
// store's decisions often do, in its title or summary ("... (supersedes RDG-D071)"). The questionnaire gates never match a
// replaced decision: citing it would send the maintainer back to a ruling he overturned.
// Only a whole decision is replaced, and only by a bare id: an id the text scopes to a clause, a half, a line or a label in
// brackets ("GG-D109 (2)", "the pad half of GG-D095", "KIT-D061 (the ui row)", "a header, recorded under GG-D073 (7)") leaves
// that decision in force (KIT-T1793, KIT-T1798). Where the scope names a clause number (or `amends: ID#n`) that clause leaves
// the question matcher's index; a scope that names no number leaves every clause indexed, so the replaced text can still match.
//
//   supersededIds(texts)         -> Set of decision ids that some decision of `texts` (whole decision files) supersedes whole
//   wholeSupersededIds(value)    -> [id] the ids a `supersedes:` value replaces whole (the one rule; retiredFrom calls it)
//   replacedClauses(texts)       -> Map<id, Set<clause number>> the clause numbers the decisions of `texts` name as replaced
//   retiredStatus(status)        -> true for a decision status that takes it out of force

import { field, frontmatterBlock } from '../../scripts/frontmatter.mjs';
import { ID_CITE_SRC } from './ids.mjs';

const RETIRED = new Set(['superseded', 'rejected', 'retired', 'reversed', 'withdrawn']);
const ID = new RegExp(ID_CITE_SRC, 'g');
const SCOPE = String.raw`(?:\d|clause|part|half|line|item|criterion)`;
const SUPERSEDES_PHRASE = new RegExp(`\\bsupersed(?:es|ing)\\s+((?:${ID_CITE_SRC})(?:\\s*(?:,|/|and|&)\\s*(?:${ID_CITE_SRC}))*)`, 'gi');
const ADJACENT_IDS = new RegExp(`(${ID_CITE_SRC})\\s+(?=${ID_CITE_SRC})`, 'g');
const SCOPE_AFTER = new RegExp(String.raw`^\s*(?:\(\s*${SCOPE}|${SCOPE}\b)`, 'i');
const BARE_ITEM = new RegExp(`^(${ID_CITE_SRC})$`);
const CLAUSE_REF = new RegExp(String.raw`(${ID_CITE_SRC})(?:#(\d+)|\s*(?:clause\s*)?((?:\(\s*\d+\s*\)\s*)+)|\s*\(\s*clause\s*(\d+))`, 'g');
const DIGITS = /\d+/g;

export const retiredStatus = (status) => RETIRED.has(String(status || '').trim().toLowerCase());

export function wholeSupersededIds(value) {
  const flat = String(value || '').replace(/\([^)]*\)/g, (p) => p.replace(/[,;/&]/g, ' ').replace(/\band\b/gi, ' '));
  return flat.replace(ADJACENT_IDS, '$1, ').split(/\s*(?:,|;|\/|&|\band\b)\s*/i).map((item) => BARE_ITEM.exec(item.trim())?.[1]).filter(Boolean);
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
    for (const id of wholeSupersededIds(field(meta, 'supersedes'))) out.add(id);
    for (const key of ['title', 'summary']) {
      for (const id of wholePhraseIds(field(meta, key))) out.add(id);
    }
  }
  return out;
}

function addClauseRefs(found, text) {
  for (const m of String(text || '').matchAll(CLAUSE_REF)) {
    const numbers = m[2] ? [m[2]] : m[3] ? m[3].match(DIGITS) : [m[4]];
    if (!found.has(m[1])) found.set(m[1], new Set());
    numbers.forEach((n) => found.get(m[1]).add(Number(n)));
  }
}

// What a replacing line says about clauses: the `supersedes:` and `amends:` values, and the title or summary from its
// "supersedes" on. A scope that names no number adds nothing.
export function replacedClauses(texts) {
  const found = new Map();
  for (const text of texts) {
    const meta = frontmatterBlock(String(text).replace(/\r\n/g, '\n'));
    for (const key of ['supersedes', 'amends']) addClauseRefs(found, field(meta, key));
    for (const key of ['title', 'summary']) {
      const value = String(field(meta, key) || '');
      const from = value.search(/\bsupersed/i);
      if (from >= 0) addClauseRefs(found, value.slice(from));
    }
  }
  return found;
}
