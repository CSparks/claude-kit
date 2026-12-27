// build-wait.mjs — `builds --wait <file>` (KIT-T1142): the one sanctioned wait for a write the build-write hold refused
// (hooks/lib/build-write-hold.mjs). It blocks, once and in the foreground, until no live build compiles <file> — the
// condition under which the refused edit passes — or until the cap, and prints who held and for how long.
//
//   builds --wait <file> [--writer <session|agent>] [--timeout <s>] [--tool-timeout <s>] [--poll <ms>]
//     exit 0  no build compiles the file (none did, or the holders ended or began their test phase); the file's writer then
//             has FREE_WINDOW_S before another writer's build that asks later may start on it (write-window.mjs, KIT-T1175)
//     exit 2  still compiling at the cap: the holder is named; hand off or work elsewhere, do not wait again in a loop
//   --timeout is cut to fit the Bash call (--tool-timeout, default 120 s) and the harness's 180 s window (wait-limits.mjs).
//
//   capSeconds(flags)                     -> the seconds the wait may block
//   waitForBuild({ file, capS, pollMs, writer }) -> { free, holders: [{ line, heldS }], waitedS }
//     the wait keeps the writer's pending-edit window open from its first reading on, so another writer's build that asks
//     after it began yields to it; one that asked earlier and can start now is waited for (KIT-T2443)
//   runWait(argv)                         -> exit code, printing the outcome

import { parseFlags } from './cli.mjs';
import { existsSync } from 'node:fs';
import { grantFor } from './build-grant.mjs';
import { commitFreeFor } from './build-probes.mjs';
import { limits as budgetLimits, liveHolds, liveTicketRecords, queueDir, slotDir } from './build-slot-store.mjs';
import { lockHolder } from './build-wait-reason.mjs';
import { widthMode } from './build-width.mjs';
import { parkedOn } from './build-window-gate.mjs';
import { compilingHolds, describeHold, heldCratesLine, holdStarter } from '../../hooks/lib/build-write-hold.mjs';
import { heldCrates } from './cargo-scope-dirs.mjs';
import { waitWindow } from './wait-limits.mjs';
import { FREE_WINDOW_S, KIND, REFUSED_WINDOW_S, openWindow } from './write-window.mjs';
import { closeBatchRefusals } from './batch-refusal.mjs';
// Names the writer a `builds --wait` without --writer belongs to (KIT-T1281).
import { namedWriter, unknownWriter } from './writer-notes.mjs';

const EXIT = { FREE: 0, HELD: 2 };
const HOLD_PROMISE = `For ${FREE_WINDOW_S}s no other writer's build of this crate, or of a crate that depends on it, that asks from now on starts before this edit lands. A build that asked before this edit began may start at any time, and each later edit of the batch holds only the builds that ask once it is on its way, so send the whole batch in one message (KIT-D236).`;
const DEFAULT_POLL_MS = 1000;
const MS_PER_SECOND = 1000;
const seconds = (ms) => Math.max(0, Math.round(ms / MS_PER_SECOND));
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export const capSeconds = (flags) => waitWindow(flags, { subagent: true }).seconds;

const queuedTickets = () => { const queue = queueDir(slotDir()); return existsSync(queue) ? liveTicketRecords(queue) : []; };

/**
 * The first queued build of another writer that compiles `file`, asked before `begun` and can start at its next poll. It goes
 * first (KIT-D236), and an edit sent now would only race it.
 */
function startsFirst({ file, writer, begun, holds, tickets, limits: read, commitFree }) {
  const asked = compilingHolds({ file, holds: tickets().filter((t) => t.writer !== writer && Date.parse(t.ts) < begun) });
  if (!asked.length) return null;
  const { budget } = read();
  const commitFreeBytes = commitFree(holds);
  const fits = (t) => grantFor({ requested: t.jobs, elastic: t.elastic, budget, held: holds, commitFreeBytes }) > 0;
  return asked.find((t) => !parkedOn(t) && !lockHolder(t, holds, widthMode()) && fits(t)) || null;
}

/**
 * Polls until no build compiles `file` and none that asked first is about to, or `capS` runs out. The writer's window opens
 * before each reading, so a build that asks later sees it (build-slot.mjs). `holders` lists every build seen, last sighting each.
 */
export async function waitForBuild({ file, capS, pollMs = DEFAULT_POLL_MS, read = liveHolds, tickets = queuedTickets, limits = budgetLimits, commitFree = commitFreeFor, writer = '' }) {
  const started = Date.now();
  const seen = new Map();
  for (;;) {
    const { begun } = openWindow({ file, writer, seconds: REFUSED_WINDOW_S, kind: KIND.REFUSED });
    const now = Date.now();
    const holds = read();
    let compiling = compilingHolds({ file, holds });
    const first = compiling.length ? null : startsFirst({ file, writer, begun, holds, tickets, limits, commitFree });
    // Reading the queue and the free memory takes seconds under load; a build that started meanwhile is in neither list above.
    if (!compiling.length && !first) compiling = compilingHolds({ file, holds: read() });
    for (const hold of compiling) seen.set(hold.pid, { line: `${describeHold(hold, now)}; started by ${holdStarter(hold)}`, heldS: Math.max(0, seconds(now - Date.parse(hold.ts))), crates: heldCrates(hold.scopeVia) });
    if (first && !seen.has(first.name)) seen.set(first.name, { line: `a build queued before this wait, which starts first: ${first.label}; started by ${holdStarter(first)}`, heldS: 0, crates: heldCrates(first.scopeVia) });
    const waitedS = seconds(now - started);
    if (!compiling.length && !first) return { free: true, holders: [...seen.values()], waitedS };
    if (now - started >= capS * MS_PER_SECOND) return { free: false, holders: [...seen.values()], waitedS };
    await sleep(pollMs);
  }
}

export async function runWait(argv) {
  const flags = parseFlags(argv);
  if (typeof flags.wait !== 'string') {
    console.error('builds --wait: a file path is required (builds --wait <file> [--timeout <s>] [--tool-timeout <s>])');
    return EXIT.HELD;
  }
  const { writer, refused } = typeof flags.writer === 'string' ? { writer: flags.writer } : namedWriter({ flag: '--wait', value: flags.wait });
  const why = refused || unknownWriter(writer);
  if (why) {
    console.error(why);
    return EXIT.HELD;
  }
  const { free, holders, waitedS } = await waitForBuild({ file: flags.wait, capS: capSeconds(flags), pollMs: Number(flags.poll) || DEFAULT_POLL_MS, writer });
  if (free) {
    openWindow({ file: flags.wait, writer, seconds: FREE_WINDOW_S, kind: KIND.FREE });
    closeBatchRefusals({ writer });
  } else {
    // The writer keeps its place before builds that ask later while it sends its next wait or edit.
    openWindow({ file: flags.wait, writer, seconds: FREE_WINDOW_S, kind: KIND.REFUSED });
  }
  if (!holders.length) {
    console.log(`builds --wait: no build is compiling ${flags.wait}; the edit passes now. ${HOLD_PROMISE}`);
    return EXIT.FREE;
  }
  for (const h of holders) console.log(`builds --wait: ${free ? 'stopped compiling after' : 'still compiling after'} ${h.heldS}s: ${h.line}`);
  const crates = free ? [] : [...new Set(holders.flatMap((h) => h.crates))].sort();
  if (crates.length) console.log(`builds --wait: ${heldCratesLine(crates)}`);
  console.log(free ? `builds --wait: ${flags.wait} is free after waiting ${waitedS}s; send the whole batch now. ${HOLD_PROMISE}` : `builds --wait: still compiling after waiting ${waitedS}s (cap reached): hand off or work elsewhere (exit ${EXIT.HELD})`);
  return free ? EXIT.FREE : EXIT.HELD;
}
