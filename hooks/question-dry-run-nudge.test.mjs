#!/usr/bin/env node
// question-dry-run-nudge.test.mjs — KIT-T1645: the main thread learns, before its first questionnaire draft, to list the
// recorded decisions the question must cite (q gates question --check-text). Orient (SessionStart, the main thread) names
// DECISION_SEARCH_STEP on its Questions line, the SubagentStart guide prints the fuller QUESTION_DRY_RUN built on the same
// step, the command runs the question-grounded clause matcher, and orient's byte budget never cuts the line.
// Run: node hooks/question-dry-run-nudge.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, reporter } from './test-harness.mjs';
import { DECISION_SEARCH_STEP, QUESTION_DRY_RUN } from './lib/agent-gate-guide.mjs';
import { fitOrientation } from './lib/orient-budget.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-dry-run-nudge');
const OVERSIZED_LINES = 2000;
const RULED = 'DE-D080';
const IDENTITY_HEADER = '--- IDENTITY & PROCESS (main thread) ---';
const sink = () => { const s = { text: '', write: (t) => { s.text += t; } }; return s; };

try {
  ok('the subagent line names the decision search before the draft, then the dry run',
    QUESTION_DRY_RUN.includes(DECISION_SEARCH_STEP) && QUESTION_DRY_RUN.includes('before you draft')
    && QUESTION_DRY_RUN.indexOf(DECISION_SEARCH_STEP) < QUESTION_DRY_RUN.indexOf('q gates question --draft <file.json>'));

  const repo = adopted(false);
  const orient = hook('orient.mjs', { hook_event_name: 'SessionStart', source: 'startup' }, repo).out;
  const identity = orient.indexOf(IDENTITY_HEADER);
  const questionsLine = orient.slice(identity).split('\n').find((l) => l.startsWith('Questions → ')) || '';
  ok('orient: the main thread\'s Questions line names the decision search before drafting',
    identity >= 0 && questionsLine.includes(`before drafting: ${DECISION_SEARCH_STEP}`));

  const guide = JSON.parse(hook('subagent-gate-guide.mjs', { hook_event_name: 'SubagentStart', agent_type: 'general-purpose', cwd: repo }, repo).out);
  ok('SubagentStart: the subagent guide carries the line', guide.hookSpecificOutput.additionalContext.includes(QUESTION_DRY_RUN));

  mkdirSync(join(repo, '.ai', 'decisions'), { recursive: true });
  writeFileSync(join(repo, '.ai', 'decisions', `${RULED}-song-layers.md`), [
    '---', `id: ${RULED}`, 'title: Generation layers: Song settings drive Scene settings', 'date: 2026-11-13', '---',
    '**Decision:** (1) Three layers, strictly ordered. (2) Event data is a pure function of its scene plus the scene seed; a scene render reads no Song tempo.', '',
  ].join('\n'));
  git(['add', '-A'], repo);
  const out = sink();
  const code = await runGates(['question', '--check-text', 'Should a scene render read the Song tempo when the event data is generated?'], { out, err: sink(), root: repo });
  ok('the named step lists a recorded decision the question restates', code === 0 && out.text.includes(`${RULED} (decision)`));

  const identityBlock = orient.slice(identity, orient.indexOf('\n=====', identity));
  const oversized = ['--- Open work', ...Array.from({ length: OVERSIZED_LINES }, (_, i) => `  T-${i} an open ticket row`), identityBlock].join('\n');
  const fit = fitOrientation(oversized);
  ok('budget: an over-long orientation is shortened and the Questions line survives', fit.demoted.length > 0 && fit.text.includes(questionsLine));
} finally {
  cleanup();
}
done();
