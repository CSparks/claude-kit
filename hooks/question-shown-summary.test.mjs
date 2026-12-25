// question-shown-summary (KIT-T1875): a kept dry-run summary that the PreToolUse hook showed the maintainer — recorded by
// Claude Code as a hook_system_message of that call — passes the after-the-call audit even when only a narration copy
// stands above the call. Prose the session wrote is judged as before: a short or narration-only summary with no shown
// summary, a shown summary of another call, or a shown summary under the brief length still fails. The session is told.
// Run: node hooks/question-shown-summary.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, hook, project, reporter, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, question } from './question-gates-fixture.mjs';
import { auditQuestionnaire } from './legacy/lib/question-audit.mjs';
import { hookShownSummary } from './legacy/lib/shown-summary.mjs';
import { summaryMessage } from './lib/summary-drafts.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-shown-summary');
const state = tmpDir('shown-summary-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const env = { CLAUDE_KIT_TURN_STATE: state, CLAUDE_KIT_BUG_STORE: project('BUG') };
const NARRATION = Buffer.from('sig:narration').toString('base64');
const questions = [question('Which approach should the streaming overlay take for the harbour scene?', 'Overlay')];
const standalone = questions;
const dir = tmpDir('shown-summary-tx-');

let n = 0;
// A dialog that cannot stand alone: a narration copy above it is no accepted summary (question-audit narrationAccepted).
const vague = [question('Which one?', 'Pick')];
function transcript({ above, shown, shownFor, questions = standalone }) {
  const id = `toolu_shown_${n}`;
  const file = join(dir, `t${n++}.jsonl`);
  const at = new Date().toISOString();
  const rows = [
    { type: 'user', timestamp: at, message: { role: 'user', content: 'Carry on with the harbour overlay.' } },
    { type: 'assistant', timestamp: at, message: { role: 'assistant', content: [...above, { type: 'tool_use', id, name: 'AskUserQuestion', input: { questions } }] } },
    ...(shown ? [{ type: 'attachment', timestamp: at, attachment: { type: 'hook_system_message', hookName: 'PreToolUse:AskUserQuestion', toolUseID: shownFor || id, hookEvent: 'PreToolUse', content: summaryMessage(shown) } }] : []),
    { type: 'user', timestamp: at, message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: id, content: 'Your questions have been answered' }] } },
  ];
  writeFileSync(file, `${rows.map((r) => JSON.stringify(r)).join('\n')}\n`);
  return { file, call: { id, input: { questions } } };
}
const narration = (text) => ({ type: 'thinking', thinking: text, signature: NARRATION });
const audit = (t) => auditQuestionnaire(t.file, t.call);
const postAudit = (t) => hook('question-brief-audit.mjs', { hook_event_name: 'PostToolUse', session_id: `s-${t.call.id}`, tool_name: 'AskUserQuestion', tool_use_id: t.call.id, tool_input: t.call.input, transcript_path: t.file }, project('AUD'), env);

try {
  const shownCase = transcript({ above: [narration('Asking which overlay to build.')], shown: LONG_SUMMARY });
  ok('the shown summary is read back for its call', hookShownSummary(shownCase.file, shownCase.call.id) === LONG_SUMMARY);
  const passed = audit(shownCase);
  ok('a hook-shown summary passes the audit over a narration copy', passed.problems.length === 0 && passed.shownByHook === true, JSON.stringify(passed.problems));
  ok('the live audit hook reports nothing for it', !/PROCESS FAILURE/.test(postAudit(shownCase).out));

  const bare = transcript({ above: [narration('Asking which overlay to build.')] });
  const bareVague = transcript({ above: [narration('Asking which overlay to build.')], questions: vague });
  ok('with nothing shown, a narration-only summary over a dialog that cannot stand alone still fails', audit(bareVague).problems.length === 1 && /PROCESS FAILURE/.test(postAudit(bareVague).out));
  const otherCall = transcript({ above: [narration('Asking which overlay to build.')], shown: LONG_SUMMARY, shownFor: 'toolu_someone_else', questions: vague });
  ok('a summary shown for another call does not count', audit(otherCall).problems.length === 1);
  const thin = transcript({ above: [narration('Asking which overlay to build.')], shown: 'Pick the overlay; impostors save 2 ms.', questions: vague });
  ok('a shown summary under the brief length does not count', audit(thin).problems.length === 1);
  const shortText = transcript({ above: [{ type: 'text', text: 'Pick one of the overlays.' }] });
  ok('session text under the brief length still fails, unchanged', audit(shortText).problems.length === 1);
  const longText = transcript({ above: [{ type: 'text', text: LONG_SUMMARY }] });
  ok('session text of the brief length still passes, unchanged', audit(longText).problems.length === 0 && !audit(longText).shownByHook);

  const root = project('SHOWN');
  const draft = join(dir, 'draft.json');
  writeFileSync(draft, JSON.stringify({ summary: LONG_SUMMARY, questions }));
  let sink = '';
  await runGates(['question', '--draft', draft], { root, cwd: root, out: { write: (s) => { sink += s; } }, err: { write: () => {} } });
  const live = hook('question-gates.mjs', { hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', tool_use_id: 'toolu_live', transcript_path: bare.file, tool_input: { questions } }, root, env);
  const outJson = (() => { try { return JSON.parse(live.out.trim().split('\n').pop()); } catch { return {}; } })();
  ok('the live call shows the summary to Chris and tells the session it did', /PASS/.test(sink) && outJson.systemMessage?.includes(LONG_SUMMARY) && /was shown to Chris above the dialog/.test(outJson.hookSpecificOutput?.additionalContext || ''), live.out.slice(0, 400));
} finally {
  cleanup();
}
done();
