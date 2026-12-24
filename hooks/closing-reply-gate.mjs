#!/usr/bin/env node
// Stop — the closing reply of the main thread (the message with no tool call) answers what he last asked, in plain words
// (KIT-T1888, RDG-D275). A reply sectioned with headings, or whose first line does not answer his question, is refused ONCE
// per distinct reply with the shortening to do. A reply over the word, line or bullet ceiling is only nudged toward concision
// on stderr, once per distinct reply, exit 0 (KIT-D189). The question is his latest message, mid-turn ones included, while no
// turn has ended since it (lib/latest-message.mjs, KIT-T1892; ceilings from lib/stop-rules-config.mjs). A reply he asked to
// expand, a subagent's report and `stop_hook_active` pass; after a questionnaire reached him in the turn the word and line
// ceilings lift, so the whole summary can be restated (KIT-D182). Runs as a rider after flush.mjs (lib/riders.mjs).
// Check-id: closing-reply. Fails open on any error.

import { firstSighting } from './block-once.mjs';
import { adopted, excludeFooter, gitRoot, pathExcluded, payload } from './lib.mjs';
import { closingProblems, concisionNudge, expandAsked, lengthOverages, shortening } from './lib/closing-reply.mjs';
import { latestMessage } from './lib/latest-message.mjs';
import { closingLimits } from './lib/stop-rules-config.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { turnCalls, turnText } from './lib/turn-text.mjs';
import { checkFault } from './lib/check-fault.mjs';

const CHECK_ID = 'closing-reply';
const QUESTION_TOOLS = new Set(['AskUserQuestion', 'request_user_input']);

try {
  const p = await payload();
  if (p.stop_hook_active || subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const turn = p.transcript_path ? turnText(p.transcript_path) : null;
  const reply = typeof p.last_assistant_message === 'string' && p.last_assistant_message.trim()
    ? p.last_assistant_message
    : [...(turn?.blocks || [])].reverse().find((b) => b.kind === 'text')?.text || '';
  const latest = p.transcript_path ? latestMessage(p.transcript_path) : null;
  if (!reply.trim() || expandAsked(latest?.text)) process.exit(0);
  const asked = p.transcript_path && turnCalls(p.transcript_path, QUESTION_TOOLS).some((c) => !c.denied);
  const limits = asked ? { ...closingLimits(root), words: Infinity, lines: Infinity } : closingLimits(root);
  const question = latest && !latest.answered ? latest.text : '';
  const problems = closingProblems(reply, question);
  const overages = lengthOverages(reply, limits);
  const session = p.session_id || 'nosession';
  if (!problems.length) {
    if (overages.length && firstSighting(`closing-nudge-${session}`, reply)) process.stderr.write(`\n${concisionNudge(overages, limits).join('\n')}\n`);
    process.exit(0);
  }
  if (!firstSighting(`closing-reply-${session}`, reply)) process.exit(0);
  process.stderr.write([
    '',
    `Closing reply off the question or sectioned (KIT-T1888, RDG-D275): ${problems.join('; ')}.`,
    'The closing reply is the one message he reads: it answers what he asked, first, in plain words.',
    ...shortening(question),
    ...(overages.length ? concisionNudge(overages, limits) : []),
    '',
    excludeFooter(CHECK_ID),
  ].join('\n'));
  process.exit(2);
} catch (e) {
  checkFault('closing-reply-gate', CHECK_ID, e);
}
process.exit(0);
