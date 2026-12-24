#!/usr/bin/env node
// Stop — a process failure with no fix agent dispatched (KIT-D168, extending KIT-D145). A process failure is
// stop, capture naming the root cause, and DISPATCH an agent the same turn to fix the cause or build the prevention;
// a capture alone closes nothing. Two kinds count: the main thread ran a `cap` or `t new` command naming a process
// failure this turn, or a gate filed one itself (the question-brief audit, prose-ask: lib/process-failure-filings.mjs,
// KIT-T1742) since the session's last dispatch. With no Agent, Task or SendMessage call this turn the stop is blocked
// ONCE per distinct capture or filing; a dispatch at a Stop settles the session's filings.
// A subagent is exempt. `stop_hook_active` allows; fails open on any error.
// Check-id: process-failure-dispatch (path glob matched against the project root, `.`).

import { firstSighting } from './block-once.mjs';
import { adopted, excludeFooter, gitRoot, pathExcluded, payload } from './lib.mjs';
import { pendingFilings, settleFilings } from './lib/process-failure-filings.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { turnCalls } from './lib/turn-text.mjs';
import { checkFault } from './lib/check-fault.mjs';

const CHECK_ID = 'process-failure-dispatch';
const SHELL_TOOLS = new Set(['Bash', 'PowerShell']);
const DISPATCH_TOOLS = new Set(['Agent', 'Task', 'SendMessage']);
const CAPTURE = /\b(?:cap|t new)\b[^\n]*process[ -]failure/i;
const CAPTURE_SHOWN_CHARS = 160;

const RULE = [
  'His rule: every process failure is followed by dispatching an agent to fix the cause or build the prevention. A capture alone',
  'does not close one. Dispatch it now (q gates agent for the tags); a kit-side cause goes to the standing kit agent.',
];

const captureMessage = (capture) => [
  '',
  'Process failure captured with no fix agent dispatched (KIT-D168, extends KIT-D145):',
  `  ${capture.replace(/\s+/g, ' ').slice(0, CAPTURE_SHOWN_CHARS)}`,
  ...RULE,
].join('\n');

const filingMessage = (filings) => [
  '',
  'Process failure filed by a gate with no fix agent dispatched (KIT-D168, KIT-T1742):',
  ...filings.map((f) => `  ${f.gate}${f.id ? ` filed ${f.id}` : ' (not filed: no kit store)'}`),
  ...RULE,
].join('\n');

function blockWith(text) {
  process.stderr.write(`${text}\n${excludeFooter(CHECK_ID)}`);
  process.exit(2);
}

try {
  const p = await payload();
  if (p.stop_hook_active || !p.transcript_path || subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const session = p.session_id || 'nosession';
  const dispatched = turnCalls(p.transcript_path, DISPATCH_TOOLS).some((c) => !c.denied);
  if (dispatched) {
    settleFilings(p.session_id);
    process.exit(0);
  }
  const capture = turnCalls(p.transcript_path, SHELL_TOOLS).map((c) => String(c.input?.command || '')).find((c) => CAPTURE.test(c));
  if (capture && firstSighting(`process-failure-dispatch-${session}`, capture)) blockWith(captureMessage(capture));
  const filings = pendingFilings(p.session_id);
  const newest = filings[filings.length - 1];
  if (newest && firstSighting(`process-failure-filed-${session}`, `${newest.at}:${newest.gate}:${newest.id}`)) blockWith(filingMessage(filings));
} catch (e) {
  checkFault('process-failure-dispatch', CHECK_ID, e);
}
process.exit(0);
