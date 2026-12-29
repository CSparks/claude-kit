// detached-cancel.mjs — `builds --cancel <run id>` (KIT-T2529): ends a queued or running `builds --run` of the caller's own
// session. The call leaves a note beside the run's record; the run's worker reads it, ends its programs the way its time limit
// does, and records the run as cancelled.
//
//   cancelNote(recordPath) -> the worker's note file
//   isCancelled(recordPath) -> the writer that asked, or ''
//   runCancel({ cwd, id, writer }) -> exit code, printing the outcome

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { RUN_STATUS, describeRun, locateRun, missingRunText, runsDir, waitRun } from './detached-run.mjs';

const END_WAIT_S = 30;
const REFUSED = 64;
const STILL_ENDING = 2;

export const cancelNote = (recordPath) => `${recordPath}.cancel`;
export const isCancelled = (recordPath) => { try { return readFileSync(cancelNote(recordPath), 'utf8').trim(); } catch { return ''; } };

const sessionOf = (writer) => String(writer || '').split('|')[0];

function refusal(record, writer) {
  if (record.status !== RUN_STATUS.RUNNING) return `run ${record.id} already ended (${record.status}); there is nothing to cancel`;
  if (!sessionOf(record.writer)) return `run ${record.id} names no session that started it, so nobody may cancel it`;
  if (sessionOf(record.writer) !== sessionOf(writer)) return `run ${record.id} was started by another session; only that session cancels it`;
  return '';
}

export function runCancel({ cwd, id, writer }) {
  const { record, roots } = locateRun(cwd, id);
  const why = record ? refusal(record, writer) : missingRunText(id, roots).replace('builds --result', 'builds --cancel');
  if (why) {
    console.error(record ? `builds --cancel: ${why}.` : why);
    return REFUSED;
  }
  writeFileSync(cancelNote(join(runsDir(record.root), `${id}.json`)), writer);
  const ended = waitRun(record.root, id, { capS: END_WAIT_S });
  console.log(describeRun(ended));
  return ended?.status === RUN_STATUS.RUNNING ? STILL_ENDING : 0;
}
