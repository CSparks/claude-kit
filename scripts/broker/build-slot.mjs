// build-slot.mjs — the machine-wide build budget (KIT-D105, KIT-T622, KIT-D135). Every Rust build from every
// project, agent and tool takes cores from ONE budget: the physical cores minus the reserve (build-budget.mjs),
// less the cores a running game or UAT session keeps. Builds that do not fit queue in arrival order; the first build of the
// queue that fits the free cores starts, so a small build passes a large one that must wait, until that large one has waited
// BYPASS_MAX_MS and the queue turns strict, so it is never starved by small ones (build-backfill.mjs, KIT-T1280); a hold past the 5-minute ceiling lets one
// small slice start beside it (build-grant.mjs). A broker daemon that holds a tree another lane of its checkout waits
// for marks its tickets `priority`, and they go ahead of that checkout's earlier ones (slot-order.mjs, KIT-T1044); a
// `cargo check` goes ahead of the queued tests of its folder, and a waiter behind a hold past 5 minutes reports it
// (long-hold-notice.mjs, KIT-T2339). A hold's `ts` is when it began. Holds and tickets live in one directory
// under the user's `.claude` shared by every checkout (build-slot-store.mjs).
//
//   acquireBuildSlot(cmd, { jobs, label, force, elastic, cwd, shouldCancel, probes, pollMs })
//     -> { cancelled, waitedMs, holder, granted, update(patch), release() }
//   `update(patch)` rewrites the live hold's record (build-phase.mjs shrinks it to a run-phase charge); the hold keeps
//   `full` (the grant) and `by` (who started it, build-origin.mjs).
//   `jobs` is the cores the build asks for (clamped to the budget). `elastic` builds start on whatever is free once
//   MIN_ELASTIC_GRANT cores are, `granted` says how many they got; a fixed build (the broker's composed `-j`) waits for
//   all of `jobs`. `cmd` that is not cargo build-shaped (and not `force`) gets a no-op slot at once. While queued the
//   call beats the daemon's heartbeat (pulse) and polls `shouldCancel(parkedMs)`, the time spent parked so far; `holder`
//   names the hold it first waited on.
//   `probes` = { physicalCores, commitFreeBytes, gameRunning } replaces the OS readings, `holdTaken()` runs once a hold is written (tests).
//   `meta` = extra fields for the record: `scope` (absolute paths the build compiles), `scopeVia` (path -> dependency chain),
//   `scopeReason` (why a scope is wide), `writer` (the agent that started it) and `targets` (the target selection, cargo-targets.mjs);
//   a write by another agent into the scope while the hold compiles is refused (hooks/lib/build-write-hold.mjs).
//   While another writer's edit in `meta.scope`, under way when the build asked, has not landed the build is parked, up to START_WAIT_S (build-window-gate.mjs):
//   it keeps polling, `onParked(window)` runs once, and every other ticket treats it like a build behind a folder lock, so a
//   parked ticket at the head of the queue never holds up the builds behind it, in any folder. `parkCapMs` replaces the cap
//   (tests); past it the ticket carries `waitedOut` and keeps its place in the queue.
//   `meta.targetDir` is the folder the build compiles into: a build waits, uncharged and out of everyone's way, while another
//   hold that still compiles holds that folder's cargo lock (build-wait-reason.mjs, KIT-T1789).

import { mkdirSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { isCargoBuild } from './cargo-subs.mjs';
import { discard } from './discard.mjs';
import { grantFor } from './build-grant.mjs';
import { commitFreeFor } from './build-probes.mjs';
import { mayStart } from './build-backfill.mjs';
import { SLOT_PREFIX, grantTurn, limits, liveHolds, liveTicketRecords, queueDir, rewriteHold, slotDir } from './build-slot-store.mjs';
import { startedBy } from './build-origin.mjs';
import { slotPriority } from './slot-priority.mjs';
import { pulse } from './stall.mjs';
import { widthMode } from './build-width.mjs';
import { parkedOn, startGate } from './build-window-gate.mjs';
import { behindSameFolder, lockHolder } from './build-wait-reason.mjs';
import { reportLongHold } from './long-hold-notice.mjs';

export { slotDir };

const POLL_MS = 500;
const TICKET_WIDTH = 15;
const RADIX = 36;
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

const NO_SLOT = { cancelled: false, waitedMs: 0, holder: null, granted: 0, update() {}, release() {} };

export function acquireBuildSlot(cmd, options = {}) {
  if (!options.force && !isCargoBuild(cmd)) return NO_SLOT;
  const turn = grantTurn();
  try { return acquire(turn, cmd, options); } finally { turn.release(); }
}

function acquire(turn, cmd, { jobs, label = String(cmd), elastic = false, cwd = process.cwd(), shouldCancel = () => false, probes = {}, pollMs = POLL_MS, meta = {}, onParked = () => {}, parkCapMs }) {
  const dir = slotDir();
  const queue = queueDir(dir);
  mkdirSync(queue, { recursive: true });
  const record = { ...meta, pid: process.pid, host: hostname(), label, cwd, jobs: Math.max(1, Number(jobs) || 1), ts: new Date().toISOString() };
  const name = `${Date.now().toString().padStart(TICKET_WIDTH, '0')}-${process.pid}-${Math.random().toString(RADIX).slice(2, 8)}`;
  const ticketPath = join(queue, name);
  const ticket = { ...record, elastic, ...(slotPriority() || {}) };
  writeFileSync(ticketPath, JSON.stringify(ticket));
  const started = Date.now();
  const gate = startGate({ scope: meta.scope, writer: meta.writer, asked: Date.parse(record.ts), capMs: parkCapMs });
  let holder = null;
  let told = false;
  let parkedMs = 0;
  let parkedAt = 0;
  for (;;) {
    const now = slotPriority();
    if (now && now.priority !== !!ticket.priority) writeFileSync(ticketPath, JSON.stringify(Object.assign(ticket, now)));
    const { budget } = limits(probes);
    const waiting = liveTicketRecords(queue);
    const holds = liveHolds(dir);
    const free = commitFreeFor(holds, probes);
    const grantTo = (asks) => grantFor({ requested: asks.jobs, elastic: asks.elastic, budget, held: holds, commitFreeBytes: free });
    const mode = widthMode();
    const parked = new Set(waiting.filter((t) => t.name !== name && parkedOn(t)).map((t) => t.name));
    const inLine = waiting.filter((t) => !parked.has(t.name));
    const idle = (t) => parked.has(t.name) || lockHolder(t, holds, mode) || behindSameFolder(inLine, t, mode);
    const window = gate.window();
    // The window still covers the scope, so the wait reached its cap: the other tickets count this one in line again.
    if (!window && parkedOn(ticket)) writeFileSync(ticketPath, JSON.stringify(Object.assign(ticket, { waitedOut: true })));
    const polledAt = Date.now();
    if (parkedAt) parkedMs += polledAt - parkedAt;
    parkedAt = window ? polledAt : 0;
    if (window && !told) { told = true; onParked(window); }
    const blocker = lockHolder(ticket, holds, mode);
    if (blocker) reportLongHold(dir, blocker, waiting);
    const lock = idle({ ...ticket, name }) || window;
    const queued = waiting.filter((t) => t.name === name || !idle(t)).map((t) => ({ name: t.name, fits: grantTo(t) > 0 }));
    if (!lock && mayStart({ name, queue: queued })) {
      const granted = grantTo({ jobs, elastic });
      if (granted && !turn.held()) {
        // What was read before the turn came may be taken since, so it is read again.
        if (turn.take()) continue;
      } else if (granted) {
        const slot = hold(dir, name, { ...record, jobs: granted }, started, holder);
        turn.release();
        probes.holdTaken?.();
        // A `builds --wait` opens its window, then reads the holds; a build writes its hold, then reads the windows. One of
        // the two always sees the other, so a wait that began before this build asked never reports a free file beside the hold.
        if (!gate.window()) { discard(ticketPath); return slot; }
        slot.release();
        continue;
      }
    }
    turn.release();
    if (shouldCancel(parkedMs)) { discard(ticketPath); return { ...NO_SLOT, cancelled: true, waitedMs: Date.now() - started }; }
    holder ??= (lock || holds[0])?.label ?? null;
    pulse();
    sleep(pollMs);
  }
}

function hold(dir, name, record, started, holder) {
  const path = join(dir, `${SLOT_PREFIX}${name}`);
  let current = { ...record, ts: new Date().toISOString(), full: record.jobs, by: startedBy() };
  writeFileSync(path, JSON.stringify(current));
  let released = false;
  return {
    cancelled: false, waitedMs: Date.now() - started, holder, granted: record.jobs,
    update(patch) { if (!released) { current = { ...current, ...patch }; rewriteHold(path, current); } },
    release() { released = true; discard(path); },
  };
}
