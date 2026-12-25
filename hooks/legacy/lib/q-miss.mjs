// Capability-miss detection for the search telemetry (KIT-T286): a grep within a few calls after
// a q that came back empty or failed, for overlapping terms, means q could not answer something
// an agent needed — that is a kit bug, filed as a ticket, never a silent fallback.
//
//   noteSearch(root, row, response, project) -> filed { id } | null   (state: turn-state slot q-miss)

import { readTurnState, writeTurnState } from '../../lib/turn-state.mjs';

const SLOT = 'q-miss';
const WINDOW_CALLS = 5;
const MIN_TERM = 3;
const MIN_OVERLAP_SHARE = 0.5;

const VALUE_FLAGS = /(?:^|\s)(?:--(?:path|not-path|type|lang|kind|project|registry|scope|limit|dir|store|status)|-[ABC])(?:=|\s+)(?:"[^"]*"|'[^']*'|\S+)/g;
const BARE_FLAGS = /(?:^|\s)(?:-{1,2}[a-z][\w-]*|\d?>&?\d?)(?=\s|$)/gi;

const words = (s) => new Set(String(s || '').toLowerCase().split(/[^a-z0-9_]+/).filter((w) => w.length >= MIN_TERM));

/** The search terms of a q command's argument text: flag names and flag values (`--type fn,struct`) are filters, not terms. */
export function queryTerms(queryText) {
  const bare = String(queryText || '').replace(VALUE_FLAGS, ' ').replace(BARE_FLAGS, ' ');
  return [...words(bare)];
}

/** Flatten a PostToolUse tool_response (string | { stdout, stderr } | content blocks) to text. */
export function responseText(resp) {
  if (!resp) return '';
  if (typeof resp === 'string') return resp;
  if (Array.isArray(resp)) return resp.map(responseText).join('\n');
  return [resp.stdout, resp.stderr, resp.output, resp.text].filter((x) => typeof x === 'string').join('\n');
}

/** Does a search text carry at least half of the smaller term set, counted against the empty q's terms? */
export function sameTerms(qTerms, text) {
  const terms = [...words(text)];
  const shared = terms.filter((w) => qTerms.includes(w)).length;
  return shared > 0 && shared / Math.min(terms.length, qTerms.length) >= MIN_OVERLAP_SHARE;
}

const emptyOrFailed = (text) => /\(no results\b/.test(text) || /^NOT searched: /m.test(text) || /^q: /m.test(text) || !text.trim();

export async function noteSearch(root, row, response, project) {
  const state = readTurnState(root, SLOT);
  if (row.kind === 'q') {
    if (emptyOrFailed(responseText(response))) {
      const cmd = `q ${row.verb || ''} ${row.queryText || ''}`.trim();
      writeTurnState(root, { terms: queryTerms(row.queryText), cmd, calls: 0 }, SLOT);
    } else if (state) writeTurnState(root, {}, SLOT);
    return null;
  }
  if (!state || !state.terms || !state.terms.length) return null;
  const calls = (state.calls || 0) + 1;
  if (calls > WINDOW_CALLS) { writeTurnState(root, {}, SLOT); return null; }
  if (!sameTerms(state.terms, `${row.pattern} ${row.queryText || ''}`)) { writeTurnState(root, { ...state, calls }, SLOT); return null; }
  writeTurnState(root, {}, SLOT);
  const { fileKitBug } = await import('../../../scripts/kit-bug.mjs');
  const { knownVerb, UNSAID } = await import('../../../scripts/q-gap.mjs');
  const verb = knownVerb(state.cmd.split(' ')[1]) || 'query';
  return fileKitBug({
    shape: `q-gap:grep-after-empty-q:${verb}`,
    title: `q gap: a grep followed an empty q ${verb} for the same terms`,
    detail: UNSAID,
    project,
  });
}
