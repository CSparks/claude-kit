// question-summary-only (KIT-D204, KIT-T2071): the text in the message carrying a questionnaire holds only what it decides. A summary
// that reports a block, a refusal, a process slip, a kit bug, a triage verdict or a commit receipt is refused by the dry run and by
// the live call (its kept summary), and the after-the-call audit reports text above the call that does so. A decision ABOUT gates
// (present tense, the subject of the choice) passes.
// Run: node hooks/question-summary-only.test.mjs

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, project, reporter, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, question } from './question-gates-fixture.mjs';
import { offTopicLines } from './lib/question-summary-only.mjs';
import { recordSummary } from './lib/summary-drafts.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-summary-only');
const REFUSED = 2;
const state = tmpDir('summary-only-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const env = { CLAUDE_KIT_TURN_STATE: state };

const INCIDENT = 'The questionnaire was refused once before it reached you: a process slip of mine (the summary also has to be saved with the dry run), now done.';
const REPORTS = [
  INCIDENT,
  'PROCESS FAILURE: the question gate blocked my first attempt.',
  'A hook blocked the call, so this is the resend.',
  'Gate too strict, recorded with gate-strictness.',
  'I filed it as a kit bug and dispatched the kit agent.',
  'Landed in commit 3e4d3f96 and pushed; runtime 93b2042b is published.',
];
const ABOUT_GATES = [
  'Decide whether the question gate refuses a summary that reports a block, or only warns about it.',
  'Option A blocks the call when a hook finds a refusal report in the summary; Option B prints a warning and lets it through.',
  'The road is blocked at the harbour gate by the new crane, so the bus route needs a detour.',
];

const capture = async (args, cwd) => {
  let out = '';
  const code = await runGates(args, { root: cwd, cwd, out: { write: (s) => { out += s; } }, err: { write: (s) => { out += s; } } });
  return { code, out };
};
const live = (root, questions, id) => hook('question-gates.mjs', { hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', tool_use_id: id, tool_input: { questions } }, root, env);

try {
  for (const line of REPORTS) ok(`a report is found: "${line.slice(0, 60)}"`, offTopicLines(line).length === 1, JSON.stringify(offTopicLines(line)));
  for (const line of ABOUT_GATES) ok(`a decision about gates or a blocked road passes: "${line.slice(0, 60)}"`, offTopicLines(line).length === 0, JSON.stringify(offTopicLines(line)));
  ok('the incident summary is found among sound sentences, and only that sentence is named', (() => {
    const found = offTopicLines(`${INCIDENT} ${LONG_SUMMARY}`);
    return found.length === 1 && found[0].startsWith('The questionnaire was refused');
  })());

  const root = project('ONLY');
  const dir = tmpDir('summary-only-tx-');
  const questions = [question('Which approach should the streaming overlay take for the harbour scene?', 'Overlay')];
  const draftFile = join(dir, 'draft.json');
  writeFileSync(draftFile, JSON.stringify({ summary: `${INCIDENT} ${LONG_SUMMARY}`, questions }));
  const dry = await capture(['question', '--draft', draftFile], root);
  ok('the dry run refuses the incident summary under summary-only, naming the sentence', dry.code === REFUSED && /== question-summary-only/.test(dry.out) && dry.out.includes('refused once before it reached you'), dry.out.slice(0, 600));
  ok('the dry run refusal says the triage waits for the first reply after the dialog', /first reply after the dialog/.test(dry.out));

  writeFileSync(draftFile, JSON.stringify({ summary: LONG_SUMMARY, questions }));
  ok('control: the same draft with only the decision summary passes', (await capture(['question', '--draft', draftFile], root)).code === 0);

  recordSummary(questions, `${INCIDENT} ${LONG_SUMMARY}`);
  const sent = live(root, questions, 'toolu_only_1');
  ok('the live call whose kept summary reports the refusal is refused', sent.code === REFUSED && /== question-summary-only/.test(sent.out), sent.out.slice(0, 600));
  ok('the live refusal tells the resend to repeat only the decision summary', /nothing else/.test(sent.out) && /first reply after the dialog/.test(sent.out));

  const repo = adopted(false);
  const bugs = project('BUGS');
  const auditEnv = () => ({ CLAUDE_KIT_REAP_STAMP_DIR: tmpDir('only-audit-'), CLAUDE_KIT_BUG_STORE: bugs });
  let n = 0;
  const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
  const call = (id) => ({ type: 'tool_use', id, name: 'AskUserQuestion', input: { questions } });
  const transcript = (...lines) => { const f = join(dir, `t${n++}.jsonl`); writeFileSync(f, [entry('user', 'Which overlay do we build?'), ...lines].join('\n')); return f; };
  const post = (file, id) => hook('question-brief-audit.mjs', { hook_event_name: 'PostToolUse', session_id: 'session-only', tool_name: 'AskUserQuestion', tool_use_id: id, tool_input: { questions }, transcript_path: file }, repo, auditEnv());
  const said = (...texts) => texts.map((t) => entry('assistant', [{ type: 'text', text: t }]));
  const answered = (id) => entry('user', [{ type: 'tool_result', tool_use_id: id, content: 'answered' }]);

  const reported = post(transcript(...said(INCIDENT, LONG_SUMMARY), entry('assistant', [call('toolu_a1')]), answered('toolu_a1')), 'toolu_a1');
  ok('the after-the-call audit reports text above the call that reports the refusal, as a process failure', reported.code === 0 && /Question-summary-only audit/.test(reported.out) && reported.out.includes('refused once before it reached you'), reported.out.slice(0, 500));
  const filed = readdirSync(join(bugs, '.ai', 'tickets')).filter((f) => f.endsWith('.md') && f !== 'INDEX.md').map((f) => readFileSync(join(bugs, '.ai', 'tickets', f), 'utf8'));
  ok('the audit files it in the kit store as a process failure naming the sentence', filed.some((t) => /reported on the work instead of only the decision/.test(t) && t.includes('refused once before it reached you')), filed.map((t) => t.slice(0, 120)).join(' || '));
  const refusedFirst = transcript(
    ...said(LONG_SUMMARY), entry('assistant', [call('toolu_b1')]),
    entry('user', [{ type: 'tool_result', tool_use_id: 'toolu_b1', is_error: true, content: 'PreToolUse:AskUserQuestion hook error: BLOCKED: this questionnaire fails 1 check' }]),
    ...said(LONG_SUMMARY), entry('assistant', [call('toolu_b2')]), answered('toolu_b2'),
  );
  const resend = post(refusedFirst, 'toolu_b2');
  ok('a resend after a refusal that carries only the decision summary (no triage line) draws no report from the audit', resend.code === 0 && resend.out.trim() === '', resend.out.slice(0, 400));
} finally {
  cleanup();
}
done();
