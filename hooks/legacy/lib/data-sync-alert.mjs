// data-sync-alert.mjs — the one pending-alert line for a claude-kit-data push that did not land. sync-data writes it
// on a failed push and clears it on a landed one; orient shows it each session until then, so a push that stays
// stuck is never silent (same channel shape as the Deck alert, scripts/deck-reach.mjs).
//
//   raiseDataSyncAlert(line)  writes the line with an ISO timestamp
//   clearDataSyncAlert()      removes it
//   dataSyncAlert()           the pending line, or null

import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const DATA_SYNC_HOME_ENV = 'CLAUDE_KIT_DATA_SYNC_HOME';

const home = () => process.env[DATA_SYNC_HOME_ENV] || join(homedir(), '.claude', 'data-sync');
const alertPath = () => join(home(), 'alert.txt');

export function raiseDataSyncAlert(line) {
  try {
    mkdirSync(home(), { recursive: true });
    writeFileSync(alertPath(), `${new Date().toISOString()} ${line}\n`);
  } catch {
    /* the stderr line and the exit status still carry the alert */
  }
}

export function clearDataSyncAlert() {
  try { rmSync(alertPath(), { force: true }); } catch { /* best effort */ }
}

export function dataSyncAlert() {
  try { return readFileSync(alertPath(), 'utf8').trim() || null; } catch { return null; }
}
