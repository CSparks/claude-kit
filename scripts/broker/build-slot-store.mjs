// build-slot-store.mjs — the on-disk state of the machine build budget (KIT-D135): one directory under
// the user's `.claude` shared by every checkout, broker and build runner.
//
//   slotDir()                -> directory (CLAUDE_KIT_BUILD_SLOT_DIR moves it, tests)
//   queueDir(dir?)           -> arrival-order tickets `<time>-<pid>-<rand>`, each { pid, host, label, cwd, jobs, ts }
//   liveTickets(queue)       -> ticket names whose process is alive, oldest first, a priority ticket ahead of its own
//                               checkout's earlier ones and a check ahead of its folder's tests (slot-order.mjs); dead
//                               ones are deleted
//   liveTicketRecords(queue) -> the same order as [{ name, jobs, elastic, targetDir }] (build-backfill.mjs reads what each ticket asks for)
//   liveHolds(dir)           -> [{ name, ...record }] holds `slot-<ticket>` whose process is alive (dead ones are deleted); a
//                               record still being written is kept, as { name, unreadable: true } (half-written.mjs)
//   rewriteHold(path, rec)   -> replaces a live hold's record atomically (build-phase.mjs resizes holds with it)
//   grantTurn(dir?)          -> { take(waitMs?) -> held, held(), release() } the one turn to decide on cores
//   limits(probes?)        -> { physical, budget, game } the budget in force now; a running game takes gameCores off it
//   freeCores(probes?)       -> the cores of the budget no hold is charged for (a compiling hold grows back into them)
//   snapshot(probes?)        -> everything the readout prints; each waiting build carries `reason`, why it waits (build-wait-reason.mjs)

import { closeSync, constants, existsSync, mkdirSync, openSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { queueDir, slotDir } from './build-slot-dir.mjs';
import { basename, dirname, join } from 'node:path';
import { buildCores, physicalCores, readBudgetConfig, reserveCores } from './build-budget.mjs';
import { commitFreeFor, gameRunning } from './build-probes.mjs';
import { discard } from './discard.mjs';
import { orderTickets } from './slot-order.mjs';
import { widthMode } from './build-width.mjs';
import { waitReason } from './build-wait-reason.mjs';
import { parkedOn } from './build-window-gate.mjs';
import { stillBeingWritten, unreadableHold } from './half-written.mjs';

export const SLOT_PREFIX = 'slot-';

export { queueDir, slotDir };

export const alive = (rec) => {
  if (!rec || rec.host !== hostname() || !Number.isInteger(rec.pid)) return false;
  try { process.kill(rec.pid, 0); return true; } catch (e) { return !!e && e.code === 'EPERM'; }
};

export const readRec = (path) => { try { return JSON.parse(readFileSync(path, 'utf8')); } catch { return null; } };

// Whether a record file that gave no live process may go. It is read once more: its writer may have handed it to a live
// process since. One that is being written, or that nobody may read for a moment, stays.
function isOver(path) {
  let text;
  try { text = readFileSync(path, 'utf8'); } catch (e) { return e.code === 'ENOENT'; }
  try { return !alive(JSON.parse(text)); } catch { return !stillBeingWritten(path); }
}

// The live tickets in queue order with what each asks for: [{ name, jobs, elastic, targetDir, scope, writer, label, merge, waitedOut, ts }].
export function liveTicketRecords(queue) {
  const entries = [];
  const recs = new Map();
  for (const name of readdirSync(queue)) {
    const rec = readRec(join(queue, name));
    if (alive(rec)) { entries.push({ name, group: rec.group, priority: rec.priority, kind: rec.kind, targetDir: rec.targetDir }); recs.set(name, rec); }
    else if (isOver(join(queue, name))) discard(join(queue, name));
  }
  return orderTickets(entries).map((name) => ({ name, jobs: recs.get(name).jobs, elastic: !!recs.get(name).elastic, targetDir: recs.get(name).targetDir, scope: recs.get(name).scope, writer: recs.get(name).writer, label: recs.get(name).label, merge: recs.get(name).merge, waitedOut: !!recs.get(name).waitedOut, ts: recs.get(name).ts }));
}

export const liveTickets = (queue) => liveTicketRecords(queue).map((t) => t.name);

// Replaces a live hold's record whole. Written beside it and renamed over it, so a reader never sees a torn file.
// A released hold is never recreated. -> true when the record landed.
export function rewriteHold(path, rec) {
  const tmp = join(dirname(path), `tmp-${basename(path)}`);
  try {
    if (!existsSync(path)) return false;
    writeFileSync(tmp, JSON.stringify(rec));
    renameSync(tmp, path);
    return true;
  } catch { discard(tmp); return false; }
}

export function liveHolds(dir = slotDir()) {
  mkdirSync(dir, { recursive: true });
  const holds = [];
  for (const name of readdirSync(dir).filter((n) => n.startsWith(SLOT_PREFIX))) {
    const path = join(dir, name);
    const rec = readRec(path);
    if (alive(rec)) holds.push({ name, ...rec });
    else if (isOver(path)) discard(path);
    else holds.push(unreadableHold(name));
  }
  return holds.sort((a, b) => String(a.ts).localeCompare(String(b.ts)));
}

// The turn to take cores: one process of the machine at a time reads the holds, decides and writes its own. It is the file
// `grant.lock`, open and shared with nobody, which Windows closes when its process ends; kit-build takes the same one
// (rust/crates/kit-broker/src/slots/grant_turn.rs). Elsewhere Node has no such open, and every process has its turn.
const EXCLUSIVE = 0x10000000; // UV_FS_O_EXLOCK, which node:fs passes on without naming it
const NOT_MY_TURN = new Set(['EBUSY', 'EPERM', 'EACCES']); // open elsewhere, or a scanner looks at it
const TURN_WAIT_MS = 2000;
const TURN_RETRY_MS = 5;
const NEVER_WOKEN = new Int32Array(new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT));

function openTurn(dir) {
  if (process.platform !== 'win32') return {};
  try {
    return { fd: openSync(join(dir, 'grant.lock'), constants.O_RDWR | constants.O_CREAT | EXCLUSIVE) };
  } catch (e) {
    if (NOT_MY_TURN.has(e.code)) return null;
    throw e;
  }
}

export function grantTurn(dir = slotDir()) {
  let taken = null;
  return {
    held: () => taken !== null,
    take(waitMs = TURN_WAIT_MS) {
      const end = Date.now() + waitMs;
      while (!(taken = openTurn(dir)) && Date.now() < end) Atomics.wait(NEVER_WOKEN, 0, 0, TURN_RETRY_MS);
      return taken !== null;
    },
    release() {
      const held = taken;
      taken = null;
      if (held?.fd !== undefined) closeSync(held.fd);
    },
  };
}

export function limits({ physicalCores: physical = physicalCores, gameRunning: game = gameRunning } = {}) {
  const cfg = readBudgetConfig();
  const cores = physical();
  const running = game(cfg.gameProcesses);
  const full = buildCores(cores, cfg);
  return { physical: cores, reserve: reserveCores(cfg), full, budget: running ? Math.max(1, full - cfg.gameCores) : full, game: running };
}

/** The cores of the budget no hold is charged for now. */
export function freeCores(probes) {
  const { budget } = limits(probes);
  return Math.max(0, budget - liveHolds().reduce((n, h) => n + (Number(h.jobs) || budget), 0));
}

export function snapshot(probes) {
  const dir = slotDir();
  mkdirSync(queueDir(dir), { recursive: true });
  const waiting = liveTickets(queueDir(dir)).map((name) => ({ name, ...readRec(join(queueDir(dir), name)) }));
  const lim = limits(probes);
  const holds = liveHolds(dir);
  const mode = widthMode();
  const commitFreeBytes = commitFreeFor(holds, probes);
  return { ...lim, holds, waiting: waiting.map((w) => ({ ...w, reason: waitReason(w, { holds, budget: lim.budget, mode, queue: waiting, parked: parkedOn(w), commitFreeBytes }) })) };
}
