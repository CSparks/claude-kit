// build-write-hold.mjs — no write lands in the files a running build is compiling (KIT-T1114). Every cargo build holds a
// slot of the machine build budget; the hold records the paths the build compiles (`scope`) and the agent that started it
// (`writer`, scripts/broker/build-run.mjs). A write by ANOTHER writer to a build input inside that scope, while the hold
// is not yet in its test phase, is refused: the build would compile half of two edits. A write elsewhere, a build input
// outside the scope, the writer's own writes, any .rs file no module chain reaches (new or existing), and a tests/ file no test
// target the build selected can read (`--test x`, `--lib`: the hold's `targets`, scripts/broker/cargo-targets.mjs, KIT-T1384) pass. A hold with no recorded scope (an older shim, a broker job) never
// refuses. The hook only refuses; it never waits (KIT-D115). The refusal names the one wait that clears it: `builds --wait`
// (scripts/broker/build-wait.mjs, KIT-T1142).
//
//   compilingHolds({ file, holds? })            -> every live hold whose build is compiling `file`, whoever started it
//   buildHoldConflict({ file, writer, holds? }) -> the hold of ANOTHER writer that compiles `file`, or null
//   describeHold(hold, now?) / holdStarter(hold) -> "pid 7, 12s, root R, cargo test" / "writer S1|a"
//   buildWaitCommand(file, writer?)             -> the exact one-call wait for `file`, with the Bash timeout it needs and the
//                                                  build-wrap writer prefix, so it passes that gate verbatim
//   holdScopeLines({ absFile, hold })           -> the refusal lines saying which dependency chain puts `absFile` in the
//                                                  build's scope and, for a wide hold, why the scope is wide (KIT-T1147)
//   buildHoldMessage({ file, absFile, hold, footer, writer, extra? }) -> the block message; says whether a build that started after a
//                                                  free `builds --wait` is NEW or the same one compiling again (KIT-T1175); `extra`
//                                                  lines (a crate the refused edit leaves half edited, KIT-T1247) follow the hold
//   noteRefusedEdit({ file, writer }) / noteEditLanded({ file, writer }) -> open the writer's write window on the file / shrink
//                                                  the writer's windows to the edit gap (scripts/broker/write-window.mjs):
//                                                  a build start yields to an edit under way when it asked (KIT-D236)
//   noteEditInFlight({ file, writer })            -> an edit passed the guard and has not landed: its window stays open
//                                                  (KIT-T1404); noteEditLanded runs when it lands (tool-write-record.mjs)

import { resolve } from 'node:path';
import { liveHolds } from '../../scripts/broker/build-slot-store.mjs';
import { isBuildInput } from '../../scripts/broker/build-globs.mjs';
import { heldCrates, inScope, scopeVia } from '../../scripts/broker/cargo-scope-dirs.mjs';
import { testFileUnread } from '../../scripts/broker/cargo-targets.mjs';
import { describeUnreadable } from '../../scripts/broker/half-written.mjs';
import { HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S } from '../../scripts/broker/wait-limits.mjs';
import { FREE_WINDOW_S, KIND, REFUSED_WINDOW_S, holdWindowsInFlight, openWindow, settleWindows, windowFor } from '../../scripts/broker/write-window.mjs';
import { shimmedCommand } from './build-wrap.mjs';
import { isUnreachableSource } from './unreachable-source.mjs';
import { toPath } from './shell-segments.mjs';
import { writerSession } from './tool-writes.mjs';

const TESTING_PHASE = 'running';
const MS_PER_SECOND = 1000;

/** True when a write to `file` could be one a running build reads: a build input some module chain reaches. */
export const isHeldKind = (file) => {
  const path = resolve(toPath(file));
  return isBuildInput(path) && !isUnreachableSource(path);
};

export function compilingHolds({ file, holds }) {
  const path = resolve(toPath(file));
  if (!isBuildInput(path) || isUnreachableSource(path)) return [];
  return (holds || liveHolds()).filter((h) => h.unreadable || (h.phase !== TESTING_PHASE && Array.isArray(h.scope) && inScope(path, h.scope) && !testFileUnread(path, h.targets)));
}

// A hold whose writer names a session but no agent (`S|`) is that session's own build, started by its main thread or by an
// agent whose id the harness did not hand the build: it never refuses an agent of the same session (KIT-T1210).
const AGENTLESS = /^[^|]+\|$/;
const sameSessionAgentless = (holdWriter, writer) => AGENTLESS.test(holdWriter) && writerSession(holdWriter) === writerSession(writer);
const isOtherWriter = (hold, writer) => hold.unreadable || ((hold.writer || '') !== writer && !sameSessionAgentless(hold.writer || '', writer));

export const buildHoldConflict = ({ file, writer = '', holds }) => compilingHolds({ file, holds }).find((h) => isOtherWriter(h, writer)) || null;

export const holdStarter = (hold) => (hold.writer ? `writer ${hold.writer}` : hold.by || 'unknown');

export function describeHold(hold, now = Date.now()) {
  if (hold.unreadable) return describeUnreadable(hold);
  const age = Math.max(0, Math.round((now - Date.parse(hold.ts)) / MS_PER_SECOND));
  return `pid ${hold.pid}, ${age}s, root ${hold.cwd}, ${String(hold.label).slice(String(hold.cwd).length + 2)}`;
}

const plainWaitCommand = (file, writer) => `builds --wait "${resolve(toPath(file)).replace(/\\/g, '/')}"${writer ? ` --writer "${writer}"` : ''} --timeout ${MAX_FOREGROUND_WAIT_S} --tool-timeout ${HARNESS_FOREGROUND_S}`;

// The call exactly as the build-wrap gate wants it sent (lib/build-wrap.mjs forms the writer export prefix), so a wait run verbatim passes it.
export const buildWaitCommand = (file, writer = '') => {
  const plain = plainWaitCommand(file, writer);
  return shimmedCommand(plain, 'Bash', undefined, writer) || plain;
};

const clock = (iso) => String(iso).slice(11, 19);

function lastWindow(file) {
  try {
    return windowFor({ file });
  } catch {
    return null;
  }
}

/** The refusal line saying what happened since `builds --wait` last returned free for the file: a new build, or the same one compiling again. */
export function afterWaitLines({ window, hold }) {
  if (!window || window.kind !== KIND.FREE) return [];
  return Date.parse(hold.ts) > Date.parse(window.ts)
    ? [`  note: this build is NEW: it started at ${clock(hold.ts)}Z, after builds --wait returned free at ${clock(window.ts)}Z`]
    : [`  note: this build was already running when builds --wait returned free at ${clock(window.ts)}Z; it began compiling again (the next target) since`];
}

/** The refusal of an edit whose batch already had an edit of this crate refused while no build holds it any more (KIT-T1281). */
export function batchRefusalMessage({ file, earlier, footer, writer = '' }) {
  return [
    `BLOCKED: an earlier edit of this batch to this crate (${earlier.file}) was refused at ${clock(earlier.ts)}Z because another writer's cargo build was compiling it (KIT-T1281); ${file} is refused too.`,
    'A batch of edits lands whole or not at all: letting the rest through would leave the crate half edited (a method refused, its users written)',
    'for every other writer. Wait once, then send the whole batch again; the refusal also lapses on its own after the marker time:',
    `  ${buildWaitCommand(earlier.file, writer)}`,
    '',
    footer,
  ].join('\n');
}

/** Records the refused edit as a pending-edit window, so the next build start of another writer yields to it. */
export function noteRefusedEdit({ file, writer }) {
  try {
    openWindow({ file, writer, seconds: REFUSED_WINDOW_S, kind: KIND.REFUSED });
  } catch {
    /* the refusal stands without its window */
  }
}

/** The writer's edit of `file` passed: its windows shrink to the gap before the next edit of the batch, never end at once. */
export const noteEditLanded = ({ file, writer }) => settleWindows({ file, writer });

/** The writer's edit of `file` passed the guard and is on its way to landing: its window stays open meanwhile (KIT-T1404). */
export const noteEditInFlight = ({ file, writer }) => holdWindowsInFlight({ file, writer });

export const heldCratesLine = (crates) => `crates that build compiles: ${crates.join(', ')}. Send no edit into any of them before a wait says free: a batch would land partly.`;

export function holdScopeLines({ absFile, hold }) {
  const chain = scopeVia(absFile, hold.scopeVia);
  const crates = heldCrates(hold.scopeVia);
  return [
    ...(chain ? [`  why this file: it is reached through ${chain}`] : []),
    ...(crates.length ? [`  ${heldCratesLine(crates)}`] : []),
    ...(hold.scopeReason ? [`  scope: wider than the build's dependency closure because ${hold.scopeReason}`] : []),
  ];
}

export function buildHoldMessage({ file, absFile = file, hold, footer, window = lastWindow(absFile), writer = '', extra = [] }) {
  return [
    `BLOCKED: a cargo build is compiling ${file}'s crate and another writer started it (KIT-T1114).`,
    `  build: ${describeHold(hold)}`,
    `  started by: ${holdStarter(hold)}`,
    ...holdScopeLines({ absFile, hold }),
    ...afterWaitLines({ window, hold }),
    ...extra,
    '',
    'A test or build run sent in the same message as this edit measured the old tree: its result is stale, never a finding.',
    'Rerun it in a message of its own after the edit lands (KIT-T1662).',
    'Edits of this batch that already landed stand: this refused edit may be the one that completes them, so retry it first.',
    'A write now lands in the sources that build reads; this edit is refused, not queued. Edits outside what the build',
    'compiles, and your own builds, are never held. Wait once, in ONE foreground call, then retry the edit:',
    `  ${buildWaitCommand(absFile, writer)}`,
    `(Bash timeout ${HARNESS_FOREGROUND_S * MS_PER_SECOND}. It returns the moment no build compiles the file, or after ${MAX_FOREGROUND_WAIT_S} s with exit 2,`,
    `naming the holder and how long it held. After it returns free, no other writer's build that asks from then on starts on the file for ${FREE_WINDOW_S} s or until your edit lands; one that asked before this refusal may start: retry the edit at once.`,
    'Past the cap, write your handoff or do work that touches no file of that crate.)',
    '',
    footer,
  ].join('\n');
}
