// decision-amends.mjs — the clause-level supersede form. A decision that replaces ONE clause of an older decision records
// `amends: KEY-D105#1` (a bare `KEY-D105` means an unnamed part); the older decision stays in force, and `q show` prints
// AMENDED (clause 1) BY the newer one above it. `supersedes:` stays the whole-decision link (retiredFrom).
//
//   amendRefs(text)                      -> [{ id, clause }] from an `amends:` value, tolerant (clause is '' for a bare id)
//   checkedAmends(text, exists, selfId?) -> the refs, refusing a bad form, itself, or an id `exists(id)` rejects
//   mergedAmends(current, added)         -> the `amends:` value holding both lists, each reference once
//   withoutSupersedes(current, ids)      -> the `supersedes:` value with those ids (and their trailing scope in parentheses) removed;
//                                           '' when no decision id is left in what remains

const REF = /([A-Z][A-Za-z0-9]*-D\d+)(?:#(\d+))?/g;
const CLAUSE_TOKEN = /^[A-Z][A-Za-z0-9]*-D\d+(?:#\d+)?$/;
const SPLIT = /[\s,]+/;
const DECISION_ID = /[A-Z][A-Za-z0-9]*-D\d+/;

export const amendRefs = (text) => [...String(text || '').matchAll(REF)].map(([, id, clause]) => ({ id, clause: clause || '' }));

export function checkedAmends(text, exists, selfId = '') {
  const tokens = String(text || '').split(SPLIT).filter(Boolean);
  const bad = tokens.find((t) => !CLAUSE_TOKEN.test(t));
  if (bad) throw new Error(`'${bad}' is not a clause reference (KEY-D####N, e.g. GG-D105#1, or a bare KEY-D###)`);
  for (const { id } of amendRefs(text)) {
    if (id === selfId) throw new Error(`${id} cannot amend itself`);
    if (!exists(id)) throw new Error(`amends ${id}, which is not in the store`);
  }
  return amendRefs(text);
}

export const mergedAmends = (current, added) => [...new Set([...String(current || '').split(SPLIT).filter(Boolean), ...String(added || '').split(SPLIT).filter(Boolean)])].join(' ');

export function withoutSupersedes(current, ids) {
  const value = String(current || '');
  if (String(ids).trim() === 'all') return '';
  const kept = String(ids).split(SPLIT).filter(Boolean).reduce((text, id) => text.replace(new RegExp(`${id}(?:\\s*\\([^)]*\\))?`, 'g'), ''), value);
  return DECISION_ID.test(kept) ? kept.replace(/\s+/g, ' ').trim() : '';
}
