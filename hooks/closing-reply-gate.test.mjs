// closing-reply-gate (KIT-T1888, RDG-D275): the closing reply of a turn is refused once when over the ceiling, sectioned,
// a bullet rollup, or when its first line does not answer his question; a reply he asked to expand passes.
// Run: node hooks/closing-reply-gate.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { TRIAGE_LINE } from './lib/block-triage.mjs';
import { closingProblems, expandAsked, shortening } from './lib/closing-reply.mjs';
import { CLOSING_DEFAULTS, closingLimits } from './lib/stop-rules-config.mjs';
import { ridersFor } from './lib/riders.mjs';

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
const ROLLUP = ['## Landed', ...Array.from({ length: L.bullets + 1 }, (_, i) => `- commit ${i}: a change`)].join('\n');

try {
  ok('limits: a short answer passes', closingProblems(SHORT, '', L).length === 0);
  ok('limits: one word over the ceiling is named with the number', closingProblems(words(L.words + 1), '', L).some((p) => p.includes(`${L.words + 1} words`)));
  ok('limits: exactly the ceiling passes', closingProblems(words(L.words), '', L).length === 0);
  ok('limits: too many lines', closingProblems(Array.from({ length: L.lines + 1 }, () => 'a line').join('\n'), '', L).some((p) => p.includes('lines')));
  ok('limits: a markdown heading is sectioning', closingProblems('## Status\nfine', '', L).includes('sectioned with headings'));
  ok('limits: a bold label line is sectioning', closingProblems('**Landed:**\nfine', '', L).includes('sectioned with headings'));
  ok('limits: a bullet rollup over the count', closingProblems(ROLLUP, '', L).some((p) => p.startsWith('a rollup of')));
  ok('limits: one long bullet', closingProblems(`Done.\n- ${words(L.bulletWords + 1)}`, '', L).some((p) => p.includes('bullet over')));
  ok('limits: fenced code is not counted', closingProblems(`Here it is.\n\`\`\`\n${words(L.words * 2)}\n\`\`\``, '', L).length === 0);
  ok('first line: an answer word passes', closingProblems('No. The warnings cleared at the restart.', 'Have the warnings cleared?', L).length === 0);
  ok('first line: an overlap with his question passes', closingProblems('The warnings cleared at the restart.', 'Have the API warnings cleared?', L).length === 0);
  ok('first line: a status rollup in place of the answer is refused', closingProblems('Two agents are running on the terrace pass.', 'Have the API warnings cleared?', L).includes('the first line does not answer his question'));
  ok('first line: no question asked, nothing judged', closingProblems('Two agents are running on the terrace pass.', 'Carry on with the roads.', L).length === 0);
  const LIFTED = { ...L, words: Infinity, lines: Infinity };
  const refusalCases = [
    ['ceilings active', L, [`at most ${L.lines} lines and ${L.words} words in all`], []],
    ['ceilings lifted', LIFTED, [`at most ${L.bullets} short bullets`, `each at most ${L.bulletWords} words`, 'no headings'], ['Infinity', 'NaN', 'lines and', 'words in all']],
  ];
  for (const [name, limits, present, absent] of refusalCases) {
    const text = shortening([], '', limits).join('\n');
    ok(`refusal text: ${name} names what applies`, present.every((s) => text.includes(s)));
    ok(`refusal text: ${name} omits what does not`, absent.every((s) => !text.includes(s)));
  }
  ok('refusal text: a long bullet with the ceilings lifted is still a problem', closingProblems(`Done.\n- ${words(L.bulletWords + 1)}`, '', LIFTED).some((p) => p.includes('bullet over')));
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
  ok('gate: an over-long reply is held with the number and the shortening', long.code === 2 && long.out.includes(`${L.words + 1} words`) && long.out.includes('Rewrite it:'));
  ok('gate: the hold carries the check id and the triage line', long.out.includes('id: closing-reply') && long.out.includes(TRIAGE_LINE));
  ok('gate: a rollup is held', stop(transcript(ROLLUP)).code === 2);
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
  ok('gate: a short answer passes', stop(transcript(SHORT)).code === 0);
  ok('gate: a reply he asked to expand passes', stop(transcript(words(L.words * 2), { user: 'Expand on that, in full.' })).code === 0);
  ok('gate: a /standup rollup passes', stop(transcript(ROLLUP, { user: '<command-message>standup</command-message>\n<command-name>/standup</command-name>' })).code === 0);
  ok('gate: after a questionnaire reached him the length ceiling lifts', stop(transcript(words(L.words + 1), { middle: [toolUse('toolu_Q', 'AskUserQuestion'), toolResult('toolu_Q')] })).code === 0);
  ok('gate: a denied questionnaire does not lift it', stop(transcript(words(L.words + 1), { middle: [toolUse('toolu_D', 'AskUserQuestion'), toolResult('toolu_D', 'PreToolUse:AskUserQuestion hook error: [x]: blocked')] })).code === 2);
  const liftedHold = stop(transcript(`Done.\n- ${words(L.bulletWords + 1)}`, { middle: [toolUse('toolu_L', 'AskUserQuestion'), toolResult('toolu_L')] }));
  ok('gate: a hold after a questionnaire prints no non-finite number', liftedHold.code === 2 && !liftedHold.out.includes('Infinity') && liftedHold.out.includes('no headings'));
  const sid = `repeat-${RUN}`;
  const file = transcript(words(L.words + 1));
  const first = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  const second = hook(GATE, { hook_event_name: 'Stop', session_id: sid, transcript_path: file }, d);
  ok('gate: the same reply is held once per session', first.code === 2 && second.code === 0);
  ok('gate: stop_hook_active passes', stop(transcript(words(L.words + 1)), { stop_hook_active: true }).code === 0);
  ok('gate: a subagent passes', stop(transcript(words(L.words + 1)), { agent_id: 'a1b2c3d4e5f6a7b8c' }).code === 0);
  ok('gate: last_assistant_message is the reply judged', stop(transcript(SHORT), { last_assistant_message: words(L.words + 1) }).code === 2);
  ok('gate: fails open on a missing transcript', stop('/no/such/file.jsonl').code === 0);
  ok('wiring: rides after flush.mjs on Stop', ridersFor('Stop', 'flush.mjs').some((r) => r.script === GATE));
} finally {
  cleanup();
}

done();
