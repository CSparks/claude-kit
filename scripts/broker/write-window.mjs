// write-window.mjs — a short window in which one writer's refused or released edit goes ahead of the next build start
// (KIT-T1175). A build hold refuses another writer's edit into its scope (hooks/lib/build-write-hold.mjs); a writer whose
// edit was refused, or whose `builds --wait` returned free, then needs a few seconds to land that edit. A build that
// starts inside those seconds would hold the file again, and back-to-back builds of one writer would starve the other.
// A build waits, up to START_WAIT_S, only for edits in its scope that were under way when it asked; an edit begun later neither
// holds it nor lengthens its wait (KIT-D236). A window's `begun` is when its edit began: its first refusal, wait or pass
// through the guard. It is null once that edit landed; such a window holds no build, it only lets the batch's next edit
// open one of its own (KIT-T1219). A writer with no window opens none by editing.
//
//   openWindow({ file, writer, seconds, kind, now? }) -> record: a live window whose edit has not landed keeps its `begun`
//   closeWindow({ file, writer })
//   holdWindowsInFlight({ file, writer, seconds?, now? }): the edit of `file` passed the guard; its window stays open at least
//     IN_FLIGHT_S, within the batch's BATCH_IDLE_S and BATCH_CEILING_S
//   settleWindows({ file, writer, seconds?, now? }): the edit of `file` landed; no window of another edit under way is lengthened
//   windowFor({ file, now? }) -> the newest live window on `file`, or null
//   blockingWindows({ scope, writer, asked?, now? }) -> the windows of OTHER writers inside `scope` whose edit began by `asked`
//     (default now) and has not landed; a scope is the packages a build compiles with their dependencies (cargo-scope-dirs.mjs)
//   waitOutWindows({ scope, writer, capS?, onWait?, sleep?, now? }) -> { waitedMs, window }: `window` is the last waited on
// Windows live as `<hash>.json` under the build-slot directory's `windows/` (build-slot-dir.mjs).

import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { discard } from './discard.mjs';
import { inScope } from './cargo-scope-dirs.mjs';
import { stillBeingWritten } from './half-written.mjs';
import { slotDir } from './build-slot-dir.mjs';
import { toPath } from '../../hooks/lib/shell-segments.mjs';
import { LONG_LIMIT_MS } from '../../hooks/lib/hook-limits.mjs';

export const REFUSED_WINDOW_S = 10;
export const FREE_WINDOW_S = 90;
export const EDIT_GAP_S = 30;
// One edit's hooks run up to the PreToolUse limit, then the PostToolUse limit, before it lands.
export const IN_FLIGHT_S = (2 * LONG_LIMIT_MS) / 1000;
// A batch keeps the writer's windows while it spends at most BATCH_IDLE_S write-idle (between an edit landing and the guard
// passing the next) and never past BATCH_CEILING_S from its first edit (KIT-T1408, KIT-T1425); time an edit spends in its
// hooks is not idle. A build start waits long enough for such a batch to land and settle, never longer.
export const BATCH_IDLE_S = 120;
export const BATCH_CEILING_S = 600;
export const START_WAIT_S = BATCH_CEILING_S + EDIT_GAP_S;
export const KIND = { REFUSED: 'refused', FREE: 'free', SETTLE: 'settle' };
const MS_PER_SECOND = 1000;
export const START_WAIT_MS = START_WAIT_S * MS_PER_SECOND;
const POLL_MS = 250;
const HASH_CHARS = 16;
const sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

const windowsDir = () => join(slotDir(), 'windows');
const normalized = (file) => resolve(toPath(file)).replace(/\\/g, '/');
const fileKey = (file) => normalized(file).toLowerCase();
const pathOf = (file, writer) => join(windowsDir(), `${createHash('sha1').update(`${fileKey(file)}|${writer}`).digest('hex').slice(0, HASH_CHARS)}.json`);

function read(path) {
  try { return JSON.parse(readFileSync(path, 'utf8')); } catch { return null; }
}

function liveWindows(now) {
  mkdirSync(windowsDir(), { recursive: true });
  return readdirSync(windowsDir()).flatMap((name) => {
    const path = join(windowsDir(), name);
    const rec = read(path);
    if (rec && rec.until > now) return [rec];
    if (rec || !stillBeingWritten(path)) discard(path);
    return [];
  });
}

const underWay = (w) => Number.isFinite(w.begun);

export function openWindow({ file, writer = '', seconds, kind, now = Date.now() }) {
  mkdirSync(windowsDir(), { recursive: true });
  const before = read(pathOf(file, writer));
  const begun = before && before.until > now && underWay(before) ? before.begun : now;
  const rec = { file: normalized(file), writer, kind, ts: new Date(now).toISOString(), begun, until: now + seconds * MS_PER_SECOND };
  writeFileSync(pathOf(file, writer), JSON.stringify(rec));
  return rec;
}

export const closeWindow = ({ file, writer = '' }) => discard(pathOf(file, writer));

const ceilingOf = (w, now) => (w.batchStart ?? now) + BATCH_CEILING_S * MS_PER_SECOND;

const windowsOf = (writer, now) => liveWindows(now).filter((w) => w.writer === writer);

/** The writer's window on `file`; an edited file with none joins the batch of the writer's other windows. */
function ownOrJoined({ file, writer, windows, now }) {
  const own = windows.find((w) => fileKey(w.file) === fileKey(file));
  if (own) return own;
  const starts = windows.map((w) => w.batchStart).filter(Number.isFinite);
  const batch = starts.length ? { batchStart: Math.min(...starts), idleMs: Math.max(...windows.map((w) => w.idleMs ?? 0)) } : {};
  const idle = windows.map((w) => w.idleSince).filter(Number.isFinite);
  return { ...openWindow({ file, writer, seconds: EDIT_GAP_S, kind: KIND.SETTLE, now }), ...batch, ...(idle.length ? { idleSince: Math.max(...idle) } : {}) };
}

// An edit the guard let through keeps its own window open at least IN_FLIGHT_S, never shorter (KIT-T1404): it can spend
// minutes in its hooks before it lands. The gap since the last landing counts toward the batch's idle budget; once
// BATCH_IDLE_S is spent, an edit in flight extends nothing.
export function holdWindowsInFlight({ file, writer = '', seconds = IN_FLIGHT_S, now = Date.now() }) {
  const windows = windowsOf(writer, now);
  if (!windows.length) return;
  const passed = ownOrJoined({ file, writer, windows, now });
  for (const w of new Set([...windows, passed])) {
    const batchStart = w.batchStart ?? now;
    const idleMs = (w.idleMs ?? 0) + (Number.isFinite(w.idleSince) ? Math.max(0, now - w.idleSince) : 0);
    const spent = idleMs >= BATCH_IDLE_S * MS_PER_SECOND || (w !== passed && underWay(w));
    const until = spent ? w.until : Math.max(w.until, Math.min(now + seconds * MS_PER_SECOND, ceilingOf({ batchStart }, now)));
    const begun = w === passed && !underWay(w) ? now : w.begun;
    writeFileSync(pathOf(w.file, writer), JSON.stringify({ ...w, begun, batchStart, idleMs, idleSince: null, until }));
  }
}

// The writer's edit of `file` landed (or failed): its write-idle clock starts, and its window ends EDIT_GAP_S later, never
// past the batch ceiling.
export function settleWindows({ file, writer = '', seconds = EDIT_GAP_S, now = Date.now() }) {
  const windows = windowsOf(writer, now);
  if (!windows.length) return;
  const landed = ownOrJoined({ file, writer, windows, now });
  for (const w of new Set([...windows, landed])) {
    const gapEnd = Math.min(now + seconds * MS_PER_SECOND, ceilingOf(w, now));
    const waiting = w !== landed && underWay(w);
    const settled = { ...w, begun: waiting ? w.begun : null, idleSince: now, until: waiting ? Math.min(w.until, gapEnd) : gapEnd };
    writeFileSync(pathOf(w.file, writer), JSON.stringify(settled));
  }
}

export function windowFor({ file, now = Date.now() }) {
  const key = fileKey(file);
  return liveWindows(now).filter((w) => fileKey(w.file) === key).sort((a, b) => String(b.ts).localeCompare(String(a.ts)))[0] || null;
}

export const blockingWindows = ({ scope, writer = '', now = Date.now(), asked = now }) => liveWindows(now)
  .filter((w) => w.writer !== writer && underWay(w) && w.begun <= asked && inScope(w.file, scope));

export function waitOutWindows({ scope, writer = '', capS = START_WAIT_S, onWait = () => {}, sleep = sleepMs, now = Date.now }) {
  const begun = now();
  let last = null;
  for (;;) {
    const blocking = blockingWindows({ scope, writer, asked: begun, now: now() });
    if (!blocking.length) return { waitedMs: now() - begun, window: last };
    if (now() - begun >= capS * MS_PER_SECOND) return { waitedMs: now() - begun, window: last };
    if (!last) onWait(blocking[0]);
    last = blocking[0];
    sleep(POLL_MS);
  }
}
