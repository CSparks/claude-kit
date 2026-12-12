// process-failure-filings — the machine-local record of process failures a gate filed itself (KIT-T1742), so the Stop gate
// process-failure-dispatch counts them like a `cap` or `t new` capture: each needs a fix agent dispatched (KIT-D168). A
// dispatch at a Stop settles every filing of the session made before it. The file lives in `<claude home>/claude-kit-state`.
//
//   recordFiling({ session, gate, id, now? })     append one filing (fileProcessFailure calls it)
//   filingEntries()                               every filing, any session: [{ at, session, gate, id }]
//   pendingFilings(session)                     [{ at, gate, id }] filings of the session since its last settle, oldest first
//   settleFilings(session, now?)                  mark every filing of the session so far as answered by a dispatch

import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { stateDir } from './reap-state.mjs';

const FILE = 'process-failure-filings.jsonl';
const MAX_LINES = 2000;

const path = () => join(stateDir(), FILE);

function readEntries() {
  try {
    return readFileSync(path(), 'utf8').split('\n').filter(Boolean).flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
  } catch { return []; }
}

function append(entry) {
  try {
    appendFileSync(path(), `${JSON.stringify(entry)}\n`);
    const entries = readEntries();
    if (entries.length > MAX_LINES) writeFileSync(path(), `${entries.slice(-MAX_LINES).map((e) => JSON.stringify(e)).join('\n')}\n`);
  } catch { /* the record is best-effort */ }
}

export const filingEntries = () => readEntries().filter((e) => !e.settled && e.gate);

export function recordFiling({ session, gate, id, now = Date.now() }) {
  if (!session) return;
  append({ at: now, session, gate: gate || '', id: id || '' });
}

export function settleFilings(session, now = Date.now()) {
  if (!session || !pendingFilings(session).length) return;
  append({ at: now, session, settled: true });
}

export function pendingFilings(session) {
  const mine = readEntries().filter((e) => e.session === session);
  const settledAt = Math.max(0, ...mine.filter((e) => e.settled).map((e) => e.at));
  return mine.filter((e) => !e.settled && e.at > settledAt).map(({ at, gate, id }) => ({ at, gate, id }));
}
