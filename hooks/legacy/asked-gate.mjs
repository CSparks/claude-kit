#!/usr/bin/env node
// Stop — blocks ONCE when a recorded question of this session ends the turn with no answer attached, with the exact command
// that attaches it (KIT-T1821). Answers are read on the question page, not in the scrollback. The transcript is read first, so
// a message typed during the turn is recorded before the check. Exempt: a subagent's stop, a question already answered or
// dismissed, `stop_hook_active`. Runs as a rider (lib/riders.mjs). Fails open. Check-id: asked-answer.

import { projectNameFor } from '../lib/project-name.mjs';
import { firstSighting } from '../block-once.mjs';
import { adopted, excludeFooter, gitRoot, pathExcluded, payload } from '../lib.mjs';
import { writePage } from '../lib/asked-page.mjs';
import { pendingNotice } from '../lib/asked-notice.mjs';
import { scanTranscript } from './lib/asked-scan.mjs';
import { askedDir, openFor } from '../lib/asked-store.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'asked-answer';

try {
  const p = await payload();
  if (p.stop_hook_active || subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (root && adopted(root) && pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const dir = askedDir();
  const session = p.session_id || 'nosession';
  if (p.transcript_path && scanTranscript(dir, { file: p.transcript_path, session, project: projectNameFor(root || p.cwd || process.cwd()) }).length) writePage(dir);
  const open = openFor(dir, session);
  if (!open.length || !firstSighting(`asked-${session}`, open.map((r) => r.id).join(','))) process.exit(0);
  process.stderr.write(`\n${pendingNotice(open)}\n${excludeFooter(CHECK_ID)}`);
  process.exit(2);
} catch (e) {
  checkFault('asked-gate', CHECK_ID, e);
}
process.exit(0);
