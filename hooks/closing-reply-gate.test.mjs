// closing-reply-gate (KIT-T1888, RDG-D275, KIT-D189): the closing reply of a turn is refused once when sectioned or when its
// first line does not answer his question; one over the length ceilings is only nudged, never refused; a reply he asked to
// expand passes.
// Run: node hooks/closing-reply-gate.test.mjs

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, HOOKS, hook, reporter, tmpDir } from './test-harness.mjs';
import { TRIAGE_LINE } from './lib/block-triage.mjs';
import { closingProblems, concisionNudge, expandAsked, lengthOverages, shortening } from './lib/closing-reply.mjs';
import { answersLine } from './lib/asked-notice.mjs';
import { REPLY_GATES } from './lib/reply-gates-run.mjs';
import { CLOSING_DEFAULTS, closingLimits } from './lib/stop-rules-config.mjs';
import { ridersFor } from './legacy/lib/riders.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('closing-reply-gate');
const GATE = 'closing-reply-gate.mjs';
const RUN = `${process.pid}-${Date.now()}`;
const dir = tmpDir('closing-reply-');
const L = CLOSING_DEFAULTS;

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const toolUse = (id, name) => entry('assistant', [{ type: 'tool_use', id, name, input: {} }]);
const toolResult = (id, content = 'ok') => entry('user', [{ type: 'tool_result', tool_use_id: id, content }]);
const transcript = (reply, { user = 'Go on.', middle = [] } = {}) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, [entry('user', user), ...middle, entry('assistant', [{ type: 'text', text: reply }])].join('\n'));
  return file;
};
const words = (count) => Array.from({ length: count }, (_, i) => `word${i}`).join(' ');
const SHORT = 'The kerb gap is fixed and pushed; the next critique round is running.';
const ROLLUP = ['Landed.', ...Array.from({ length: L.bullets + 1 }, (_, i) => `- commit ${i}: a change`)].join('\n');
const HEADED = '## Status\nfine';
const NUDGE = 'Concision nudge';

try {
  ok('limits: a short answer passes', closingProblems(SHORT, '').length === 0 && lengthOverages(SHORT, L).length === 0);
  ok('length: one word over the ceiling is named with the number', lengthOverages(words(L.words + 1), L).some((p) => p.includes(`${L.words + 1} words`)));
  ok('length: exactly the ceiling is not over', lengthOverages(words(L.words), L).length === 0);
  ok('length: too many lines', lengthOverages(Array.from({ length: L.lines + 1 }, () => 'a line').join('\n'), L).some((p) => p.includes('lines')));
  ok('length: a bullet rollup over the count', lengthOverages(ROLLUP, L).some((p) => p.startsWith('a rollup of')));
  ok('length: one long bullet', lengthOverages(`Done.\n- ${words(L.bulletWords + 1)}`, L).some((p) => p.includes('bullet over')));
  ok('length: fenced code is not counted', lengthOverages(`Here it is.\n\`\`\`\n${words(L.words * 2)}\n\`\`\``, L).length === 0);
  ok('length: a lifted ceiling is never over', lengthOverages(words(L.words * 3), { ...L, words: Infinity, lines: Infinity }).length === 0);
  ok('length is never a problem that refuses', closingProblems(words(L.words * 3), '').length === 0 && closingProblems(ROLLUP, '').length === 0);
  ok('limits: a markdown heading is sectioning', closingProblems('## Status\nfine', '').includes('sectioned with headings'));
  ok('limits: a bold label line is sectioning', closingProblems('**Landed:**\nfine', '').includes('sectioned with headings'));
  ok('first line: an answer word passes', closingProblems('No. The warnings cleared at the restart.', 'Have the warnings cleared?').length === 0);
  ok('first line: an overlap with his question passes', closingProblems('The warnings cleared at the restart.', 'Have the API warnings cleared?').length === 0);
  ok('first line: a status rollup in place of the answer is refused', closingProblems('Two agents are running on the terrace pass.', 'Have the API warnings cleared?').includes('the first line does not answer his question'));
  ok('first line: no question asked, nothing judged', closingProblems('Two agents are running on the terrace pass.', 'Carry on with the roads.').length === 0);
  // The line the asked hook orders a reply to begin with, built by the hook's own function.
  const announced = answersLine([{ words: 'Have the API warnings cleared?', project: 'kit', answers: [{ text: 'They cleared at the restart.' }] }], 'http://127.0.0.1:4319/questions');
  const QUESTION = 'Is the second lane wired?';
  const refused = (reply, question = QUESTION) => closingProblems(reply, question).includes('the first line does not answer his question');
  ok('answers line: it is skipped and the real answer under it passes', !refused(`${announced}\n\nYes, the second lane is wired.`));
  ok('answers line: a rollup under it is still refused', refused(`${announced}\n\nTwo agents are running on the terrace pass.`));
  ok('answers line: its own words never count as overlap', refused(`${announced}\nTwo agents are running.`, 'Have the API warnings cleared?'));
  ok('answers line: with nothing under it the question is unanswered', refused(announced));
  ok('answers line: a second copy is judged like any other line', refused(`${announced}\n${announced}\nYes.`));
  ok('answers line: below the first line it is not skipped and the first line is judged', refused(`Two agents are running.\n${announced}`));
  ok('answers line: a first line that only opens the same way is judged', refused('Answers since your last message: two agents are running.\nYes, it is wired.'));
  const refusal = shortening('Have the API warnings cleared?').join('\n');
  ok('refusal text: quotes his question, demands no length', refusal.includes('Have the API warnings cleared?') && !/\d+ words|lines in all|at most|ceiling/.test(refusal));
  const nudge = concisionNudge(['150 words, over the soft ceiling of 120'], L).join('\n');
  ok('nudge text: names the overage, says soft and never a block, keeps what the reader needs', nudge.includes('150 words') && /soft/.test(nudge) && /not a block/.test(nudge) && /what the reader needs/.test(nudge));
  const liftedNudge = concisionNudge(['x'], { ...L, words: Infinity, lines: Infinity }).join('\n');
  ok('nudge text: a lifted ceiling prints no non-finite number', !/Infinity|NaN/.test(liftedNudge));
  ok('expand: "give me the full list" is an expand ask', expandAsked('Give me the full list of what landed'));
  ok('expand: a plain question is not', !expandAsked('What landed overnight?'));
  ok('expand: a slash command turn is exempt', expandAsked('<command-message>standup</command-message>\n<command-name>/standup</command-name>') && expandAsked('/prime'));
  ok('expand: a path in his words is not a command', !expandAsked('Is the /tmp folder full?'));
  ok('config: closing_reply_max_words overrides the ceiling', (() => {
    const d = adopted(false);
    writeFileSync(join(d, '.ai', 'config.yml'), 'closing_reply_max_words: 200\n');
    return closingLimits(d).words === 200 && closingLimits(d).lines === L.lines;
  })());

  const d = adopted(false);
  let s = 0;
  const stop = (file, extra = {}) => hook(GATE, { hook_event_name: 'Stop', session_id: `s${RUN}-${s++}`, transcript_path: file, ...extra }, d);

  const long = stop(transcript(words(L.words + 1)));
  ok('gate: an over-long reply is nudged with the number, never held', long.code === 0 && long.out.includes(NUDGE) && long.out.includes(`${L.words + 1} words`));
  ok('gate: the nudge carries no exclusion footer or triage line', !long.out.includes('id: closing-reply') && !long.out.includes(TRIAGE_LINE));
  const rollup = stop(transcript(ROLLUP));
  ok('gate: a bullet rollup is nudged, never held', rollup.code === 0 && rollup.out.includes(NUDGE));
  const sectioned = stop(transcript(HEADED));
  ok('gate: a sectioned reply is held with the shortening, the check id and the triage line', sectioned.code === 2 && sectioned.out.includes('Rewrite it:') && sectioned.out.includes('id: closing-reply') && sectioned.out.includes(TRIAGE_LINE));
  const both = stop(transcript(`${HEADED}\n${words(L.words + 1)}`));
  ok('gate: a held reply that is also long carries the nudge too', both.code === 2 && both.out.includes(NUDGE));
  const off = stop(transcript('Two agents are running on the terrace pass.', { user: 'Have the API warnings cleared?' }));
  ok('gate: a first line that misses his question is held and quotes it', off.code === 2 && off.out.includes('Have the API warnings cleared?'));
  ok('gate: his question is judged across the turn\'s tool calls', stop(transcript('Two agents are running on the terrace pass.', { user: 'Have the API warnings cleared?', middle: [toolUse('toolu_B', 'Bash'), toolResult('toolu_B')] })).code === 2);
  const turnEnd = JSON.stringify({ type: 'system', subtype: 'turn_duration' });
  const queued = (prompt) => JSON.stringify({ type: 'attachment', attachment: { type: 'queued_command', prompt } });
  const STATUS = 'Two agents are running on the terrace pass.';
  ok('gate: a question a closing reply already answered is not judged again', stop(transcript(STATUS, { user: 'Have all the assets been fixed?', middle: [entry('assistant', [{ type: 'text', text: 'No, two remain.' }]), turnEnd, entry('user', '<task-notification>agent done</task-notification>')] })).code === 0);
  ok('gate: his later mid-turn statement is the latest message, so the stale question is not judged', stop(transcript(STATUS, { user: 'Have all the assets been fixed?', middle: [toolUse('toolu_C', 'Bash'), toolResult('toolu_C'), queued('That needs to be a KIT enforced rule.')] })).code === 0);
  ok('gate: his later mid-turn question is judged', stop(transcript(STATUS, { user: 'Fix the kerbs.', middle: [queued('Have the API warnings cleared?')] })).code === 2);
  ok('gate: a queued agent notice is not his message', stop(transcript(STATUS, { user: 'Have the API warnings cleared?', middle: [queued('<task-notification>agent done</task-notification>')] })).code === 2);
  const quiet = stop(transcript(SHORT));
  ok('gate: a short answer passes with no nudge', quiet.code === 0 && !quiet.out.includes(NUDGE));
  const expanded = stop(transcript(`${HEADED}\n${words(L.words * 2)}`, { user: 'Expand on that, in full.' }));
  ok('gate: a reply he asked to expand passes with no nudge', expanded.code === 0 && !expanded.out.includes(NUDGE));
  const standup = stop(transcript(ROLLUP, { user: '<command-message>standup</command-message>\n<command-name>/standup</command-name>' }));
  ok('gate: a /standup rollup passes with no nudge', standup.code === 0 && !standup.out.includes(NUDGE));
  const lifted = stop(transcript(words(L.words + 1), { middle: [toolUse('toolu_Q', 'AskUserQuestion'), toolResult('toolu_Q')] }));
  ok('gate: after a questionnaire reached him the length ceiling lifts, so no nudge', lifted.code === 0 && !lifted.out.includes(NUDGE));
  const denied = stop(transcript(words(L.words + 1), { middle: [toolUse('toolu_D', 'AskUserQuestion'), toolResult('toolu_D', 'PreToolUse:AskUserQuestion hook error: [x]: blocked')] }));
  ok('gate: a denied questionnaire does not lift it: the nudge shows', denied.code === 0 && denied.out.includes(NUDGE));
  const liftedHold = stop(transcript(`${HEADED}\n- ${words(L.bulletWords + 1)}`, { middle: [toolUse('toolu_L', 'AskUserQuestion'), toolResult('toolu_L')] }));
  ok('gate: a hold after a questionnaire prints no non-finite number', liftedHold.code === 2 && !liftedHold.out.includes('Infinity') && !liftedHold.out.includes('NaN'));
  const sid = `repeat-${RUN}`;
  const file = transcript(HEADED);
  const first = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  const second = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  ok('gate: the same sectioned reply is held once per session', first.code === 2 && second.code === 0);
  const nsid = `nudge-${RUN}`;
  const nfile = transcript(words(L.words + 1));
  const nfirst = hook(GATE, { hook_event_name: 'Stop', session_id: nsid, transcript_path: nfile }, d);
  const nsecond = hook(GATE, { hook_event_name: 'Stop', session_id: nsid, transcript_path: nfile }, d);
  ok('gate: the same long reply is nudged once per session', nfirst.out.includes(NUDGE) && !nsecond.out.includes(NUDGE) && nsecond.code === 0);
  ok('gate: stop_hook_active passes', stop(transcript(HEADED), { stop_hook_active: true }).code === 0);
  ok('gate: a subagent passes', stop(transcript(HEADED), { agent_id: 'a1b2c3d4e5f6a7b8c' }).code === 0);
  ok('gate: last_assistant_message is the reply judged', stop(transcript(SHORT), { last_assistant_message: HEADED }).code === 2);
  ok('gate: fails open on a missing transcript', stop('/no/such/file.jsonl').code === 0);
  ok('wiring: rides after flush.mjs on Stop', ridersFor('Stop', 'flush.mjs').some((r) => r.script === GATE));

  // The dry run and the live check give one verdict on the same text (KIT-T2159).
  const labelled = ['**Landed:**', '- the kerb gap', '- the bridge seam', '', '**Next:**', '- the critique round'].join('\n');
  const dryRun = async (text) => {
    const draft = join(dir, `draft${n++}.txt`);
    writeFileSync(draft, text);
    let out = '';
    const sink = { write: (chunk) => { out += chunk; } };
    const code = await runGates(['reply', '--draft', draft, '--transcript', transcript(text)], { cwd: d, out: sink, err: sink });
    return { code, out };
  };
  const dryLabelled = await dryRun(labelled);
  ok('one verdict: two bold labels over bullet lists are held live', stop(transcript(labelled)).code === 2);
  ok('one verdict: the dry run refuses the same text and names the check', dryLabelled.code === 2 && dryLabelled.out.includes('== closing-reply-gate ==') && dryLabelled.out.includes('sectioned with headings'));
  const dryLong = await dryRun(words(L.words + 1));
  ok('one verdict: the dry run prints the soft length nudge the live check gives', dryLong.out.includes(NUDGE) && dryLong.out.includes(`${L.words + 1} words`), dryLong.out);
  const replyJudges = readdirSync(HOOKS).filter((f) => f.endsWith('.mjs') && !/\.test\.mjs$|fixture/.test(f))
    .filter((f) => readFileSync(join(HOOKS, f), 'utf8').includes('last_assistant_message'));
  const unrun = replyJudges.filter((f) => !REPLY_GATES.includes(f));
  ok(`one verdict: the dry run runs every hook that judges the reply text${unrun.length ? ` (missing: ${unrun.join(', ')})` : ''}`, replyJudges.includes(GATE) && !unrun.length);
} finally {
  cleanup();
}

done();
