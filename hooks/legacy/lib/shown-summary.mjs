// shown-summary — the questionnaire summary the PreToolUse hook itself showed to the maintainer (KIT-T1875). question-gates.mjs
// returns a kept dry-run summary as a systemMessage; Claude Code shows it to the user and records it in the transcript as a
// `hook_system_message` attachment of that tool call. The after-the-call audit reads that record: only text the hook
// displayed counts here, never prose the session wrote, which the audit judges by its own rule.
//
//   hookShownSummary(file, callId) -> the summary shown for that call, '' when none was

import { readFileSync } from 'node:fs';
import { SUMMARY_PREFIX } from '../../lib/summary-drafts.mjs';

const SHOWN_TYPE = 'hook_system_message';
const PRE_TOOL = /^PreToolUse\b/;

export function hookShownSummary(file, callId) {
  if (!file || !callId) return '';
  let text = '';
  try { text = readFileSync(file, 'utf8'); } catch { return ''; }
  for (const line of text.split('\n')) {
    if (!line.includes(SHOWN_TYPE) || !line.includes(callId)) continue;
    let entry;
    try { entry = JSON.parse(line); } catch { continue; }
    const a = entry?.attachment;
    if (a?.type !== SHOWN_TYPE || a.toolUseID !== callId || !PRE_TOOL.test(String(a.hookName || a.hookEvent || ''))) continue;
    const content = typeof a.content === 'string' ? a.content : '';
    if (content.startsWith(SUMMARY_PREFIX)) return content.slice(SUMMARY_PREFIX.length).trim();
  }
  return '';
}
