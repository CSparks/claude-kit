// long-hold-notice.mjs — a build that has held its target folder past 5 minutes while others wait for it is told to its
// session's coordinator, naming the waiters (KIT-T2339). The first waiter to see it writes one notice for the hold; the
// hook broken-crate-notice delivers it on the coordinator's next tool call and renames it `.told`, or drops it when the
// hold is over by then. Nothing is stopped.
//
//   reportLongHold(dir, hold, queue, now?) -> true when a notice was written
//     hold: a live hold; queue: the queued tickets [{ writer, label, targetDir }]

import { existsSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { isLongHold } from './build-grant.mjs';
import { sameFolder } from './build-wait-reason.mjs';

export const NOTICE_DIR = 'long-hold-notices';
const PENDING = '.notice';
const TOLD = '.told';
const KEPT_MS = 2 * 60 * 60000;
const MS_PER_MINUTE = 60000;

const agentOf = (writer) => {
  const [, agent] = String(writer || '').split('|');
  return agent ? `agent ${agent}` : 'the main thread';
};

function sweep(folder, now) {
  for (const name of readdirSync(folder)) {
    const path = join(folder, name);
    try { if (now - statSync(path).mtimeMs > KEPT_MS) rmSync(path, { force: true }); } catch { /* gone meanwhile */ }
  }
}

export function reportLongHold(dir, hold, queue, now = Date.now()) {
  const session = String(hold.writer || '').split('|')[0].replace(/[^\w-]/g, '');
  if (!session || !isLongHold(hold, now)) return false;
  const folder = join(dir, NOTICE_DIR);
  const base = join(folder, `${session}--${hold.name}`);
  if (existsSync(base + PENDING) || existsSync(base + TOLD)) return false;
  const waiters = queue.filter((t) => sameFolder(t.targetDir, hold.targetDir)).map((t) => `  ${agentOf(t.writer)}: ${t.label}`);
  const minutes = Math.floor((now - Date.parse(hold.ts)) / MS_PER_MINUTE);
  const text = [
    `A build has held its target folder for ${minutes} min, past 5, and other builds wait for it (KIT-T2339).`,
    `holder, ${agentOf(hold.writer)} (pid ${hold.pid}): ${hold.label}`,
    'waiting when this was written:',
    ...waiters,
    'Nothing was stopped, and no run is stopped automatically.',
  ].join('\n');
  try {
    mkdirSync(folder, { recursive: true });
    sweep(folder, now);
    writeFileSync(base + PENDING, `${text}\n`, { flag: 'wx' });
  } catch { return false; /* a courtesy: a failed write never holds up the waiting build */ }
  return true;
}
