// gate-strictness — the machine-local record of how strict each gate is (KIT-D190): every hook block with the check that
// fired, and the verdict on whether the work it stopped was reasonable. A check whose blocks repeatedly stopped reasonable
// work is a candidate to loosen; loosening itself always goes to the maintainer first. Process-failure captures a gate
// filed itself (lib/process-failure-filings.mjs) join the report by check id. The file lives in `<claude home>/claude-kit-state`.
//
//   recordBlock({ session, agent?, check, project, line, now? }) append one hook block (compat-core calls it on every exit 2); `agent` is a subagent's id; no session = a test run, nothing recorded
//   readEvents()                                                -> every recorded block and verdict
//   recordVerdict({ check, stopped, note, session?, now? })     append the verdict on a check's block: stopped = reasonable work was stopped
//   strictnessReport({ events?, filings?, minStops? })          -> { checks, candidates }: per check blocks, captures, stopped, fair, examples
//   reportLines(report)                                         -> the plain lines `gate-strictness report` prints
//   LOOSEN_MIN_STOPS                                            stopped-reasonable-work verdicts before a check is a loosen candidate

import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isGateDryRun } from './gate-dry-flag.mjs';
import { filingEntries } from './process-failure-filings.mjs';
import { stateDir } from './reap-state.mjs';

export const LOOSEN_MIN_STOPS = 3;
const FILE = 'gate-strictness.jsonl';
const MAX_LINES = 5000;
const EXAMPLES_SHOWN = 3;
const NOTE_MAX = 200;

const path = () => join(stateDir(), FILE);
const clip = (text) => String(text || '').replace(/\s+/g, ' ').trim().slice(0, NOTE_MAX);

export function readEvents() {
  try {
    return readFileSync(path(), 'utf8').split('\n').filter(Boolean).flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
  } catch { return []; }
}

function append(entry) {
  if (isGateDryRun()) return;
  try {
    appendFileSync(path(), `${JSON.stringify(entry)}\n`);
    const entries = readEvents();
    if (entries.length > MAX_LINES) writeFileSync(path(), `${entries.slice(-MAX_LINES).map((e) => JSON.stringify(e)).join('\n')}\n`);
  } catch { /* the record is best-effort */ }
}

export function recordBlock({ session = '', agent = '', check, project = '', line = '', now = Date.now() }) {
  if (!check || !session) return;
  append({ at: now, kind: 'block', session, ...(agent ? { agent } : {}), check, project, line: clip(line) });
}

export function recordVerdict({ check, stopped, note = '', session = '', now = Date.now() }) {
  if (!check) return;
  append({ at: now, kind: 'verdict', session, check, stopped: Boolean(stopped), note: clip(note) });
}

const rowFor = (rows, check) => {
  if (!rows.has(check)) rows.set(check, { check, blocks: 0, captures: 0, stopped: 0, fair: 0, examples: [] });
  return rows.get(check);
};

export function strictnessReport({ events = readEvents(), filings = filingEntries(), minStops = LOOSEN_MIN_STOPS } = {}) {
  const rows = new Map();
  for (const e of events) {
    if (e.kind === 'block') rowFor(rows, e.check).blocks += 1;
    if (e.kind !== 'verdict') continue;
    const row = rowFor(rows, e.check);
    if (!e.stopped) { row.fair += 1; continue; }
    row.stopped += 1;
    if (e.note && row.examples.length < EXAMPLES_SHOWN) row.examples.push(e.note);
  }
  for (const f of filings) rowFor(rows, f.gate).captures += 1;
  const checks = [...rows.values()].sort((a, b) => b.stopped - a.stopped || b.blocks - a.blocks || a.check.localeCompare(b.check));
  return { checks, candidates: checks.filter((c) => c.stopped >= minStops), minStops };
}

export function reportLines({ checks, candidates, minStops }) {
  if (!checks.length) return ['No gate blocks recorded yet.'];
  const lines = [candidates.length
    ? `Loosen candidates (${minStops}+ blocks that stopped reasonable work; loosening goes to the maintainer first):`
    : `No check has ${minStops} or more blocks that stopped reasonable work.`];
  for (const c of candidates) {
    lines.push(`  ${c.check}: ${c.stopped} stopped reasonable work, ${c.fair} fair, ${c.blocks} blocks, ${c.captures} process-failure captures`);
    for (const note of c.examples) lines.push(`    e.g. ${note}`);
  }
  lines.push('All checks (stopped reasonable work / fair / blocks / captures):');
  for (const c of checks) lines.push(`  ${c.check}: ${c.stopped} / ${c.fair} / ${c.blocks} / ${c.captures}`);
  return lines;
}
