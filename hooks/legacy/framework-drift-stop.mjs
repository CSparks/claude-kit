#!/usr/bin/env node
// Stop — a session ends while framework work it made is not on the framework's main (KIT-D202, KIT-D203). A framework file the
// session wrote with an Edit or Write tool (its own transcript and its subagents') that is still uncommitted, or any local commit
// not on origin/main in a framework checkout it wrote into, blocks the stop ONCE per distinct set of such work with the way to land it.
// A session that wrote no framework file is never held; work the session did not write is only listed at session start
// (hooks/lib/orient/framework-drift.mjs). `stop_hook_active` and a subagent's stop allow; fails open on any error.
// Check-id: framework-drift-stop (path glob matched against the project root, `.`).

import { firstSighting } from '../block-once.mjs';
import { adopted, excludeFooter, gitRoot, pathExcluded, payload } from '../lib.mjs';
import { sessionWrittenPaths } from './lib/framework-drift/session-writes.mjs';
import { unfinishedFrameworkWork, unfinishedLines } from './lib/framework-drift/unfinished.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'framework-drift-stop';

const message = (list) => [
  '',
  'Framework work left behind (KIT-D202, KIT-D203): this session wrote framework files that are not on the framework\'s main:',
  ...unfinishedLines(list),
  'Land it before the session ends: copy the files to D:\\dev\\framework-backups\\<date>, finish them to compiling, commit with their ticket,',
  'push to the framework\'s main and re-pin the games. A stash, a parked patch or leaving it for an absent owner is no landing.',
  'Work another session reconciles right now: say so in the closing reply and stop again.',
].join('\n');

try {
  const p = await payload();
  if (p.stop_hook_active || !p.transcript_path || subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const written = sessionWrittenPaths(p.transcript_path);
  if (!written.size) process.exit(0);
  const list = unfinishedFrameworkWork({ written });
  if (!list.length) process.exit(0);
  const lines = unfinishedLines(list).join('\n');
  if (!firstSighting(`framework-drift-stop-${p.session_id || 'nosession'}`, lines)) process.exit(0);
  process.stderr.write(`${message(list)}\n${excludeFooter(CHECK_ID)}`);
  process.exit(2);
} catch (e) {
  checkFault('framework-drift-stop', CHECK_ID, e);
}
process.exit(0);
