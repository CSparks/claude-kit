// handback-seen.mjs — did a worker see a run's result, or is it still working (KIT-T1814)? The reconciler (handback.mjs)
// lists a finished run as unread when it ended after its agent's last end; a worker resumed by SendMessage that keeps
// starting runs and reading them is not an ended worker, and its runs are not unread.
//
//   resumedAndLive(row, nowMs)              -> true when the roster says the agent was resumed after its last end and its
//                                              transcript was written lately; false when the live state cannot be known
//   seenByAgent(dir, row, job, jobs)        -> true when the agent started another run after `job` finished, or its transcript
//                                              names the run id or its output file in an entry written after it finished
//     job: { id, fin: { ts } }, jobs: every job of the agent ({ id, submittedAt? })

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { isLive, transcriptPaths } from './subagent-transcript.mjs';

export const resumedAndLive = (row, nowMs) => Boolean(row.resumedAt) && String(row.resumedAt) > String(row.ts) && isLive(row, nowMs);

function runRecord(dir, id) {
  try { return JSON.parse(readFileSync(join(dir, 'runs', `${id}.json`), 'utf8')); } catch { return null; }
}

const startedAt = (dir, job) => job.submittedAt || runRecord(dir, job.id)?.startedAt || '';
const baseName = (path) => String(path || '').split(/[\\/]/).pop();

function transcriptMentions(row, needles, since) {
  return transcriptPaths(row).some((path) => {
    let text;
    try { text = readFileSync(path, 'utf8'); } catch { return false; }
    return text.split('\n').some((line) => {
      if (!needles.some((n) => line.includes(n))) return false;
      try { return String(JSON.parse(line).timestamp || '') > since; } catch { return false; }
    });
  });
}

export function seenByAgent(dir, row, job, jobs) {
  const since = job.fin.ts;
  if (jobs.some((o) => o.id !== job.id && startedAt(dir, o) > since)) return true;
  const out = baseName(runRecord(dir, job.id)?.out);
  return transcriptMentions(row, [job.id, ...(out ? [out] : [])], since);
}
