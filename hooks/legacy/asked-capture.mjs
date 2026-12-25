#!/usr/bin/env node
// UserPromptSubmit + PostToolUse — records the questions the maintainer writes, with his exact words, the time, the project and
// the session (KIT-T1821). The prompt carries the message that starts a turn; a message typed while a turn runs reaches no
// prompt hook, so the transcript is read for new messages at each tool call. Agent reports, task notices and hook text are
// never his questions. Prints the exact command that attaches the answer. A prompt also carries the answers to the questions
// that same session asked, given since the last one, as one line for the reply to open with. Runs as a rider (lib/riders.mjs). Fails open; subagents
// record nothing.

import { adopted, gitRoot, payload, pathExcluded } from '../lib.mjs';
import { askedDir, markTold, unannounced } from '../lib/asked-store.mjs';
import { questionsUrl, writePage } from '../lib/asked-page.mjs';
import { addressNotice, answersNotice, recordedNotice } from '../lib/asked-notice.mjs';
import { addressTold, liveLease, markAddressTold, webDir } from '../lib/web-ui.mjs';
import { captureMessages, humanMessages, scanOrSkip, scanTranscript } from './lib/asked-scan.mjs';
import { projectNameFor } from '../lib/project-name.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'asked-capture';

try {
  const p = await payload();
  if (subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (root && adopted(root) && pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const dir = askedDir();
  const session = p.session_id || 'nosession';
  const project = projectNameFor(root || p.cwd || process.cwd());
  const event = p.hook_event_name || 'UserPromptSubmit';
  const made = [];
  if (event === 'UserPromptSubmit') {
    const prompt = typeof p.prompt === 'string' ? p.prompt : '';
    const messages = humanMessages([{ type: 'user', message: { content: prompt }, timestamp: new Date().toISOString() }]);
    made.push(...captureMessages(dir, { project, session, messages, source: 'prompt' }));
    if (p.transcript_path) made.push(...scanOrSkip(dir, { file: p.transcript_path, session, project }));
  } else if (p.transcript_path) {
    made.push(...scanTranscript(dir, { file: p.transcript_path, session, project }));
  }
  const unseen = event === 'UserPromptSubmit' ? unannounced(dir, { session, project }) : [];
  const web = webDir();
  const tellAddress = event === 'UserPromptSubmit' && liveLease(web) && !addressTold(web);
  if (made.length || unseen.length || tellAddress) {
    writePage(dir);
    const parts = [];
    if (tellAddress) {
      markAddressTold(web);
      parts.push(addressNotice(questionsUrl(dir)));
    }
    if (unseen.length) {
      markTold(dir, unseen.map((r) => r.id), { session });
      parts.push(answersNotice(unseen, questionsUrl(dir)));
    }
    if (made.length) parts.push(recordedNotice(made));
    process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: event, additionalContext: parts.join('\n\n') } })}\n`);
  }
} catch (e) {
  checkFault('asked-capture', CHECK_ID, e);
}
process.exit(0);
