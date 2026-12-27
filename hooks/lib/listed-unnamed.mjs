// listed-unnamed — the commits the prompt-time notice (landed-notice) listed for this session that no reply has named.
// The closing reply is held once per commit until it names it, whether or not this turn committed anything (KIT-T2428).
//
//   missedListed(root, session, transcript, reply) -> { alert, record() }; alert is '' when nothing is missed or the
//   reply waives it. A waiver with its reason answers for every commit listed so far: record() keeps those as told

import { namedInReply, unsaidIn } from './announced-landings.mjs';
import { readTurnState, writeTurnState } from '../lib.mjs';

const NO_ALERT = /\[no-?alert\b/i;
const WAIVED = /\[no-?alert:\s*[^\]\s<][^\]]*\]/i;
const MAX_SHOWN = 12;
const SHORT_SHA = 7;

export function missedListed(root, session, transcript, reply) {
  const safe = String(session || '').replace(/[^A-Za-z0-9_-]/g, '_');
  const slot = `land-listed-${safe}`;
  const told = new Set(readTurnState(root, slot)?.told ?? []);
  const listed = (readTurnState(root, `landed-notice-${safe}`)?.listed ?? []).filter((sha) => !told.has(sha)).map((sha) => ({ sha }));
  const unnamed = listed.length ? unsaidIn(transcript, listed) : [];
  const answered = new Set(namedInReply(unnamed, reply).map((c) => c.sha));
  const missed = unnamed.filter((c) => !answered.has(c.sha));
  const silent = { alert: '', record: () => {} };
  if (!missed.length) return silent;
  const record = () => writeTurnState(root, { told: [...told, ...missed.map((c) => c.sha)] }, slot);
  if (NO_ALERT.test(reply)) return WAIVED.test(reply) ? { alert: '', record } : silent;
  const shown = missed.slice(0, MAX_SHOWN).map((c) => c.sha.slice(0, SHORT_SHA)).join(', ');
  const alert = `\n⚑ LANDING ALERT — the prompt-time notice listed ${missed.length} commit(s) no reply has named: ${shown}.\n`
    + '  Name each in the reply with what it does, or write "[no-alert: <reason>]" (KIT-T2428).\n';
  return { alert, record };
}
