// data-sync-report.mjs — run the data-repo push and say what happened, loudly when it did not land.
//   pushAndReport(dataRoot, { earlier }) -> the Stop hook's exit status
// A landed push clears the pending alert. A failed one writes the alert orient shows each session, and blocks the
// Stop once per distinct failure (block-once) so the session sees it; a repeat only prints the line.

import { firstSighting, clearSighting } from '../../block-once.mjs';
import { triageFooter } from '../../lib/block-triage.mjs';
import { clearDataSyncAlert, raiseDataSyncAlert } from './data-sync-alert.mjs';
import { aheadCount, syncPush } from './data-sync.mjs';

const KIND_ADVICE = {
  conflict: 'resolve the named files by hand: git fetch, git rebase origin/main in the data repo, then push',
  blocked: 'commit or stash the named uncommitted edits, then the next Stop pushes',
  fetch: 'check the network and the remote, then the next Stop pushes',
  push: 'check the remote and credentials: git push in the data repo shows the refusal',
  'merge-commit': 'rebase the local history by hand in the data repo, then push',
  unsupported: 'update git (merge-tree --write-tree needs 2.38 or newer) or rebase by hand',
};

function failureLine(dataRoot, result, pending) {
  const files = result.files?.length ? ` Files: ${result.files.join(', ')}.` : '';
  return `DATA SYNC FAILED (${result.kind}): ${pending} commit(s) of ${dataRoot} are NOT on the remote, so other machines cannot see them. ${result.error ?? ''}${files} Fix: ${KIND_ADVICE[result.kind]}.`.replace(/\s+/g, ' ');
}

export function pushAndReport(dataRoot, { earlier = 0 } = {}) {
  const scope = `${dataRoot}#push`;
  let result;
  try {
    result = syncPush(dataRoot);
  } catch (e) {
    result = { ok: false, kind: 'unsupported', error: `the sync crashed: ${e.message}` };
  }
  if (result.ok) {
    clearDataSyncAlert();
    clearSighting(scope);
    const how = result.rebased ? ' (rebased onto the remote\'s new commits)' : '';
    process.stderr.write(earlier
      ? `[sync-data] pushed ${earlier} earlier unpushed commit(s) of claude-kit-data${how}\n`
      : `[sync-data] committed + pushed claude-kit-data${how}\n`);
    return 0;
  }
  const line = failureLine(dataRoot, result, aheadCount(dataRoot));
  raiseDataSyncAlert(line);
  if (firstSighting(scope, `${result.kind}:${(result.files ?? []).join(',')}`)) {
    process.stderr.write(`\n[sync-data] ${line}\n${triageFooter()}`);
    return 2;
  }
  process.stderr.write(`[sync-data] ${line}\n`);
  return 0;
}
