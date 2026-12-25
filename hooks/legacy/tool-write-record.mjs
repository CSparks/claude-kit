#!/usr/bin/env node
// PostToolUse (Write|Edit) — records the file an Edit or Write tool just wrote, with the hash of its content, in the
// accepted-writes ledger hand-write-detect reads (KIT-T888). A write that landed here passed pre-write; a shell call
// that overlapped it is not blamed for this file while it still holds this content. A file outside every adopted repo
// goes to the file-writer record commit-gate checks a `-F` message against (KIT-T1135). A landed edit also shortens its
// writer's write windows to the edit gap (scripts/broker/write-window.mjs, KIT-T1404). On PostToolUseFailure the edit
// wrote nothing: it only ends the edit's in-flight hold the same way (KIT-T1425). Never blocks; fails open.

import { payload, gitRootOfFile, adopted } from '../lib.mjs';
import { repoRelative } from '../turn-writes.mjs';
import { contentHashOf } from '../lib/shell-snapshot.mjs';
import { holdsInput, recordPredictedWrite, recordToolWrite, writerId } from '../lib/tool-writes.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { recordFileWrite } from './lib/message-file-owner.mjs';
import { noteEditLanded } from '../lib/build-write-hold.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const FAILED = 'PostToolUseFailure';

try {
  const p = await payload();
  const file = (p.tool_input && p.tool_input.file_path) || '';
  const root = file ? gitRootOfFile(file) : '';
  const writer = writerId(p.session_id, subagentId(p));
  if (p.hook_event_name === FAILED) {
    if (root && adopted(root) && p.session_id) noteEditLanded({ file, writer });
  } else if (root && adopted(root)) {
    const rel = repoRelative(root, file);
    // A created file holds the Write's content alone. Its prediction is recorded here too, since a pre-write ended at its time
    // limit records none, and without it an overlapping shell call's claim on the file never releases (KIT-T2238).
    const created = p.tool_name === 'Write' && (p.tool_response || {}).type === 'create';
    if (rel && created) recordPredictedWrite(root, rel, file, p.tool_input, writer);
    if (rel) recordToolWrite(root, rel, contentHashOf(root, rel), Date.now(), writer, { foreign: !holdsInput(file, p.tool_input) });
    if (p.session_id) noteEditLanded({ file, writer });
  } else if (file) {
    recordFileWrite(file, contentHashOf('', file), writer);
  }
} catch (e) {
  checkFault('tool-write-record', 'write-ledger', e);
}
process.exit(0);
