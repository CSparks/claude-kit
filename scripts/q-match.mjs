// q-match.mjs — the matching step of `q code`, ended by a time limit even in the middle of one regex match. A pattern
// such as `(a.*\n)*b` over a whole file can backtrack for years, and a clock read between files never sees it.
//
//   endsWithin(ms, work)                        -> true when the synchronous `work` ended within `ms`, false when it was cut off
//   matchFiles(candidates, { matcher, spanRe, whole, bodyOf }, ms)
//        -> { perFile: [{ path, text, hits, whole, spans }], read, at }; `at` is the file being matched when time ran out, or null

import { Script } from 'node:vm';
import { multilineSpans } from './q-multiline.mjs';

const TIMED_OUT = 'ERR_SCRIPT_EXECUTION_TIMEOUT';
const SLOT = 'claude-kit.q-match';
// Only code entered through a Script can be cut off, so the script calls the work left in the slot.
const callSlot = new Script(`globalThis[Symbol.for('${SLOT}')]()`);

export function endsWithin(ms, work) {
  if (ms < 1) return false;
  const slot = Symbol.for(SLOT);
  globalThis[slot] = work;
  try {
    callSlot.runInThisContext({ timeout: Math.ceil(ms) });
    return true;
  } catch (e) {
    if (e.code === TIMED_OUT) return false;
    throw e;
  } finally {
    delete globalThis[slot];
  }
}

// The newline ending a file starts no line.
export function splitLines(text) {
  const lines = text.split('\n');
  if (lines.length && lines[lines.length - 1] === '') lines.pop();
  return lines;
}

function hitsIn(path, text, { matcher, spanRe, whole }) {
  if (spanRe) {
    const spans = multilineSpans(text, spanRe);
    return spans.length ? { path, text, hits: spans.map((s) => s.start), spans } : null;
  }
  const hits = [];
  const lines = splitLines(text);
  lines.forEach((l, i) => { if (matcher(l)) hits.push(i); });
  return hits.length ? { path, text, hits, whole: whole ? hits.filter((i) => whole(lines[i])).length : hits.length } : null;
}

export function matchFiles(candidates, how, ms) {
  const perFile = [];
  let read = 0;
  let at = null;
  const ended = endsWithin(ms, () => {
    for (const c of candidates) {
      at = c.path;
      let text;
      try { text = how.bodyOf(c); } catch { read++; continue; }
      const found = hitsIn(c.path, text, how);
      if (found) perFile.push(found);
      read++;
    }
  });
  return { perFile, read, at: ended ? null : at };
}
