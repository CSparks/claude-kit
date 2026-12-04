// question-standalone (KIT-D182, KIT-T1741): each question line names what is being decided and each option description says
// what it does on a concrete example, so the dialog makes sense with nothing else on screen. The red fixture is the GrooveGrid
// Chair / Save questionnaire that reached the maintainer with no summary he could see (KIT-T1741).
// Run: node hooks/question-standalone-gate.test.mjs

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, gate, option, question, storeWithDecisions } from './question-gates-fixture.mjs';
import { questionGateWired } from './question-gate-wiring.mjs';
import { runGates } from '../scripts/q-gates.mjs';
import { GATES, gateText } from './lib/gate-protocol.mjs';
import { standaloneProblems } from './lib/question-standalone.mjs';

const { ok, done } = reporter('question-standalone-gate');
const GATE = 'question-standalone-gate.mjs';
const BLOCK = 2;
const PASS = 0;
const ROOT = fileURLToPath(new URL('..', import.meta.url));

const CHAIR = question('When a dropped ensemble track enters a role that already holds tracks, which chair does it take?', 'Chair', [
  option('(Recommended) Join behind', 'Dropped tracks take the chairs after the existing ones; the current line-up keeps chair 1 and the lead.'),
  option('Take chair 1', 'Dropped tracks go first in each role; existing tracks move down and Song mode leans on the new sounds.'),
]);
const SAVE = question('What does saving an ensemble capture?', 'Save', [
  option('(Recommended) Selected tracks', 'Chris selects the tracks; each is saved with its role, so a partial band like a rhythm section can be an ensemble.'),
  option('Every role track', 'One click saves every track that holds a role; always the whole band.'),
]);
const SAVE_FIXED = question('What does Save as ensemble store: only the tracks Chris selects, or every track that holds a role?', 'Save', [
  option('(Recommended) Selected tracks', 'Saves only the tracks Chris picks, for example bass and drums as a rhythm section ensemble.'),
  option('Every role track', 'Saves every track that holds a role, so a project with 6 role tracks always saves all 6.'),
]);

try {
  ok('wired into hooks.json for AskUserQuestion (through question-gates)', questionGateWired(GATE));
  const root = storeWithDecisions();
  const run = (qs, extra = {}) => gate(GATE, root, qs, extra);

  const real = run([CHAIR, SAVE]);
  ok('the real Chair / Save questionnaire is refused before the call', real.code === BLOCK, real.out);
  ok('the block names the option with no example, the check id, the decision, the dry run and the exclusion surface',
    real.out.includes('"Save" option "Every role track"') && real.out.includes('no concrete example') && real.out.includes('question-standalone')
    && real.out.includes('KIT-D182') && real.out.includes('q gates question --draft') && real.out.includes('.claude-kit-ignore.yaml'));
  ok('the block keeps the summary out of the questionnaire (KIT-D173)', real.out.includes('never inside the questionnaire'));
  ok('the same questionnaire rewritten to stand alone passes', run([CHAIR, SAVE_FIXED]).code === PASS, run([CHAIR, SAVE_FIXED]).out);
  ok('control: the shared default question passes', run([question('Which approach does the harbour overlay take for distant boats?')]).code === PASS);

  const problems = (q, d) => standaloneProblems([question(q, 'H', [option('(Recommended) A', d)])]);
  const GOOD_Q = 'Which way should the harbour overlay draw distant boats?';
  ok('a question line under six words is a problem', problems('Which one?', 'Draws every boat at full detail, about 3 ms per frame.').some((p) => p.where === 'question'));
  ok('tags do not count as words of the question line', problems('Which one? [options-checked: none apply: nothing in the store governs this]', 'Draws every boat at full detail, about 3 ms per frame.').some((p) => p.where === 'question'));
  ok('a question line that points at the summary is a problem', problems('Which of the options described above should ship first?', 'Draws every boat at full detail, about 3 ms per frame.').some((p) => /points at the summary/.test(p.why)));
  ok('a description under six words is a problem', problems(GOOD_Q, 'Ships it now.').length === 1);
  ok('a description that says "see above" is a problem', /points at the summary/.test(problems(GOOD_Q, 'Takes the plan as described above, nothing more to it.')[0]?.why || ''));
  ok('a description that names "Option A" of the summary is a problem', problems(GOOD_Q, 'Picks Option A from the list and builds it right away.').length === 1);
  ok('a description with no example is a problem', problems(GOOD_Q, 'Draws every boat the same way and keeps things simple.').length === 1);
  const examples = [
    'Draws distant boats as flat cards, for example the ferry past the pier.',
    'Draws distant boats as flat cards, such as the ferry past the pier.',
    'Draws every boat in full, about 3 ms per frame on the laptop.',
    'Draws distant boats as cards; the "Harbour calm" preset keeps them.',
    'Draws distant boats as cards while the Harbour scene stays calm.',
    'Draws distant boats as cards, like the ferry beyond the pier.',
  ];
  ok('a marker phrase, a number, a quoted name, a named thing or "like" each count as an example', examples.every((d) => problems(GOOD_Q, d).length === 0), examples.filter((d) => problems(GOOD_Q, d).length).join(' | '));
  ok('the speaker names and a sentence-start capital do not count as a named thing', problems(GOOD_Q, 'Chris picks the boats himself. Then Claude draws them all.').length === 1);
  ok('a capital after a full stop is a sentence start, not a named thing', problems(GOOD_Q, 'It draws boats. Every boat is drawn the same way.').length === 1);

  ok('request_user_input is judged the same', run([CHAIR, SAVE], { tool_name: 'request_user_input' }).code === BLOCK);
  ok('another tool is ignored', hook(GATE, { tool_name: 'Bash', tool_input: { questions: [SAVE] } }, root).code === PASS);
  ok('garbage stdin fails open', hook(GATE, 'not json', root).code === PASS);
  writeFileSync(join(root, '.claude-kit-ignore.yaml'), 'question-standalone:\n  - "**"\n');
  ok('the ignore file lifts the gate', run([SAVE]).code === PASS);
  writeFileSync(join(root, '.claude-kit-ignore.yaml'), '');

  const draftDir = tmpDir('qstandalone-draft-');
  const dry = async (value) => {
    const file = join(draftDir, `draft-${Math.random().toString(36).slice(2)}.json`);
    writeFileSync(file, JSON.stringify(value));
    let out = '';
    const code = await runGates(['question', '--draft', file], { root: adopted(false), out: { write: (s) => { out += s; } }, err: { write: () => {} } });
    return { code, out };
  };
  const drafted = await dry({ summary: LONG_SUMMARY, questions: [CHAIR, SAVE] });
  ok('the dry run lists the standalone block through the gate', drafted.code === BLOCK && drafted.out.includes('== question-standalone-gate =='), drafted.out);
  ok('the dry run passes the rewritten questionnaire', (await dry({ summary: LONG_SUMMARY, questions: [CHAIR, SAVE_FIXED] })).code === PASS);

  const protocol = gateText('question');
  ok('q gates question lists the check and the hook', protocol.includes('question-standalone') && protocol.includes('makes sense alone') && GATES.question.hooks.includes('question-standalone-gate'));
  const globalSource = readFileSync(join(ROOT, 'user-config', 'CLAUDE.global.md'), 'utf8');
  ok('the global questionnaire protocol names the rule, the gate and the process failure', /dialog still makes sense alone \(KIT-D182/.test(globalSource) && globalSource.includes('`question-standalone`') && /stored only as a narration copy is a process failure/.test(globalSource.replace(/\s+/g, ' ')));
  ok('KIT-T1747: the global protocol and q gates question give the closing-reply remedy for a narration copy', /restate the whole summary in the turn's closing reply/.test(globalSource.replace(/\s+/g, ' '))
    && protocol.includes("restate the whole summary in the turn's closing reply"));
  ok('the /decide command names the rule', /makes sense alone \(KIT-D182\)/.test(readFileSync(join(ROOT, 'commands', 'decide.md'), 'utf8')));
} finally {
  cleanup();
}
done();
