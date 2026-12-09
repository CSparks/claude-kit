// question-summary-delivery (KIT-T1875): a questionnaire draft that passes `q gates question --draft` with its summary has that
// summary shown to the maintainer above the dialog (a systemMessage) when the live call carries the same questions, unless a
// text block of the turn already holds it; a refused live call is saved as a draft file and the refusal names its dry run; a
// refused dry run writes <draft>.fixed.json with the recommendation moves made.
// Run: node hooks/question-summary-delivery.test.mjs

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, hook, project, reporter, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, option, question } from './question-gates-fixture.mjs';
import { fixedQuestions } from './lib/question-skeleton.mjs';
import { questionsKey } from './lib/summary-drafts.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-summary-delivery');
const REFUSED = 2;
const state = tmpDir('summary-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const env = { CLAUDE_KIT_TURN_STATE: state };

const capture = async (args, cwd) => {
  let out = '';
  let err = '';
  const code = await runGates(args, { root: cwd, cwd, out: { write: (s) => { out += s; } }, err: { write: (s) => { err += s; } } });
  return { code, out, err };
};

const NARRATION_SIGNATURE = Buffer.from('sig:narration').toString('base64');
function transcript(dir, name, blocks) {
  const file = join(dir, `${name}.jsonl`);
  writeFileSync(file, [
    JSON.stringify({ type: 'user', timestamp: new Date().toISOString(), message: { role: 'user', content: 'Carry on with the harbour overlay.' } }),
    JSON.stringify({ type: 'assistant', timestamp: new Date().toISOString(), message: { role: 'assistant', content: blocks } }),
  ].join('\n') + '\n');
  return file;
}
const narration = (text) => ({ type: 'thinking', thinking: text, signature: NARRATION_SIGNATURE });

const live = (root, questions, tx, id = 'toolu_sum_1') => hook('question-gates.mjs', { hook_event_name: 'PreToolUse', tool_name: 'AskUserQuestion', tool_use_id: id, transcript_path: tx, tool_input: { questions } }, root, env);
const shown = (r) => { try { return JSON.parse(r.out.trim().split('\n').pop()).systemMessage || ''; } catch { return ''; } };

try {
  const moved = fixedQuestions([question('Which approach should the harbour overlay take now?', 'Overlay', [option('Keep full detail', 'Draws 40 boats at 3 ms per frame.'), option('Impostors far away', 'Recommended: saves 2 ms per frame beyond 200 m.')])]);
  ok('the skeleton moves a marker from a description to that label and puts it first', moved.questions[0].options[0].label === '(Recommended) Impostors far away' && moved.changes.length === 2, JSON.stringify(moved));
  const second = fixedQuestions([question('Which approach should the harbour overlay take now?', 'Overlay', [option('Keep full detail', 'Draws 40 boats.'), option('(Recommended) Impostors', 'Saves 2 ms.')])]);
  ok('a marked option that is not first moves first', second.questions[0].options[0].label === '(Recommended) Impostors' && second.changes.length === 1);
  const none = fixedQuestions([question('Which approach should the harbour overlay take now?', 'Overlay', [option('Keep full detail', 'Draws 40 boats.'), option('Impostors', 'Saves 2 ms.')])]);
  ok('with no marker anywhere nothing is guessed', none.changes.length === 0 && none.questions[0].options[0].label === 'Keep full detail');

  const root = project('SUM');
  const dir = tmpDir('summary-tx-');
  const questions = [question('Which approach should the streaming overlay take for the harbour scene?', 'Overlay')];
  const draftFile = join(dir, 'draft.json');
  writeFileSync(draftFile, JSON.stringify({ summary: LONG_SUMMARY, questions }));
  const dry = await capture(['question', '--draft', draftFile], root);
  ok('a passing draft with a summary is kept for the live call', dry.code === 0 && /summary is kept/.test(dry.out), dry.out);

  const narrated = live(root, questions, transcript(dir, 'narrated', [narration('Asking which overlay to build.')]));
  ok('the live call shows the kept summary to the maintainer when only a narration copy stands above it', narrated.code === 0 && shown(narrated).includes(LONG_SUMMARY), narrated.out);
  const written = live(root, questions, transcript(dir, 'written', [{ type: 'text', text: LONG_SUMMARY }]));
  ok('a summary already stored as text is not shown twice', written.code === 0 && !shown(written), written.out);
  const other = [question('Which colour should the harbour cranes be painted this week?', 'Cranes')];
  ok('a questionnaire with other questions gets no kept summary', !shown(live(root, other, transcript(dir, 'other', []))) && questionsKey(other) !== questionsKey(questions));

  const unmarked = [question('Which approach should the streaming overlay take for the harbour scene?', 'Overlay', [option('Keep full detail', 'Draws 40 boats at 3 ms per frame, for example the full fleet.'), option('Impostors', 'Recommended: saves 2 ms per frame beyond 200 m, for example the outer moorings.')])];
  const refused = live(root, unmarked, transcript(dir, 'refused', []), 'toolu_sum_refused');
  const saved = (refused.out.match(/saved as (\S+?\.json)/) || [])[1] || '';
  ok('a refused live call is saved and the refusal names the dry run of that file', refused.code === REFUSED && saved && refused.out.includes(`q gates question --draft ${saved}`), refused.out.slice(0, 600));
  ok('the saved draft holds the questions and a summary slot', saved && existsSync(saved) && JSON.parse(readFileSync(saved, 'utf8')).questions[0].header === 'Overlay' && /summary/.test(JSON.parse(readFileSync(saved, 'utf8')).summary));

  const badFile = join(dir, 'bad.json');
  writeFileSync(badFile, JSON.stringify({ summary: LONG_SUMMARY, questions: unmarked }));
  const badDry = await capture(['question', '--draft', badFile], root);
  const fixedFile = join(dir, 'bad.fixed.json');
  ok('a refused dry run writes the skeleton with the marker moved', badDry.code === REFUSED && existsSync(fixedFile) && JSON.parse(readFileSync(fixedFile, 'utf8')).questions[0].options[0].label === '(Recommended) Impostors', badDry.out.slice(-500));
  ok('the skeleton keeps the draft summary', existsSync(fixedFile) && JSON.parse(readFileSync(fixedFile, 'utf8')).summary === LONG_SUMMARY);
} finally {
  cleanup();
}
done();
