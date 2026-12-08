// t-sign.mjs — a decision that signs work marks the tickets it names (KIT-T1820). Signed work is the maintainer's go-ahead; the
// ticket text written before it ("Unsigned") goes stale, so the mark lives in the ticket's own frontmatter, where orient reads it
// (hooks/lib/orient/signed-not-built.mjs).
//
//   checkedSigns(root, list) -> [ticket id]       every named ticket must exist in the store; throws on the first that does not
//   stampSigned(root, decisionId, ids)            `signed_by:` gains the decision id and History gains a `(signed)` line, once per decision
//   signTickets(root, decisionId, list) -> { id, path, tickets }
//                                                 the verb `t sign <decision-id> <ticket-id...>` for a decision on disk: stamps the
//                                                 tickets and adds them to the decision's `signs:` line
//   unsignedNamed(root, text) -> [ticket id]      the tickets a decision text that says it signs work names, for the `t sign` hint

import { readFileSync, writeFileSync } from 'node:fs';
import { field, splitFrontmatter } from './frontmatter.mjs';
import { readIdConfig } from './id-utils.mjs';
import { appendUnderSection, stamp } from './md-body.mjs';
import { findItemFile } from './q-show.mjs';
import { findTicket, setField } from './t/ticket-file.mjs';

const SIGNS_WORD = /\bsign(?:s|ed|ing)\b/i;
const DECISION_ID = /^[A-Za-z][A-Za-z0-9]*-D\d+$/;

export const SIGN_USAGE = 't sign <decision-id> <ticket-id...>: mark the tickets a decision signed (t decide --signs <ids> does it when recording)';

export const idList = (list) => String(list || '').split(/[\s,]+/).filter(Boolean);
const added = (current, more) => [...new Set([...idList(current), ...more])].join(' ');

export function checkedSigns(root, list) {
  const ids = idList(list);
  for (const id of ids) {
    try { findTicket(root, id); } catch { throw new Error(`ticket ${id} is not in the store; --signs names tickets that exist`); }
  }
  return ids;
}

export function stampSigned(root, decisionId, ids) {
  for (const id of ids) {
    const ticket = findTicket(root, id);
    if (!ticket.parts) throw new Error(`${id}: no frontmatter block to update`);
    const already = idList(field(ticket.parts.fm, 'signed_by')).includes(decisionId);
    const fm = setField(ticket.parts.fm, 'signed_by', added(field(ticket.parts.fm, 'signed_by'), [decisionId]));
    const body = already ? ticket.parts.rest : appendUnderSection(ticket.parts.rest, 'History', `- [${stamp()}] (signed) ${decisionId} signs this ticket`);
    writeFileSync(ticket.path, ticket.parts.open + fm + ticket.parts.close + body);
  }
}

export function signTickets(root, decisionId, list) {
  if (!DECISION_ID.test(decisionId)) throw new Error(`t sign: '${decisionId}' is not a decision id (KEY-D###)`);
  const path = findItemFile(decisionId, root);
  if (!path || !/[\\/]decisions[\\/]/.test(path)) throw new Error(`t sign: no decision ${decisionId} in the store`);
  const ids = checkedSigns(root, list);
  if (!ids.length) throw new Error(SIGN_USAGE);
  stampSigned(root, decisionId, ids);
  const text = readFileSync(path, 'utf8');
  const parts = splitFrontmatter(text);
  writeFileSync(path, parts.open + setField(parts.fm, 'signs', added(field(parts.fm, 'signs'), ids)) + parts.close + parts.rest);
  return { id: decisionId, path, tickets: ids };
}

export function unsignedNamed(root, text) {
  const { key } = readIdConfig(root);
  if (!key || !SIGNS_WORD.test(String(text))) return [];
  const named = [...new Set(String(text).match(new RegExp(`\\b${key}-T\\d+\\b`, 'g')) || [])];
  return named.filter((id) => { try { return Boolean(findTicket(root, id)); } catch { return false; } });
}
