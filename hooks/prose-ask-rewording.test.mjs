// prose-ask rewording (KIT-T1883): the prose-ask refusal prints, for the phrase it matched, a wording that passes when the
// sentence only describes; every printed wording passes the matcher, and the gate itself refuses exactly as before.
// Run: node hooks/prose-ask-rewording.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { proseAskMatches } from './lib/prose-ask.mjs';
import { CONCRETE_LEAD, REWORDINGS, rewordingFor, rewriteSentence } from './lib/prose-ask-rewording.mjs';

const { ok, done } = reporter('prose-ask-rewording');
const RUN = `${process.pid}-${Date.now()}`;
const INCIDENT = 'Dispatched the planner.\n\n- **Questions:** the plan needs your decision, with options.';

try {
  for (const r of REWORDINGS) ok(`the ${r.kind} wording passes the matcher: ${r.example}`, proseAskMatches(r.example).length === 0);

  const [match] = proseAskMatches(INCIDENT);
  ok('control: the incident sentence still matches, on "needs your decision"', match && /needs your decision/i.test(match.phrase));
  ok('the incident phrase gets the report wording', rewordingFor(match.phrase).example.includes('lists any open questions in its report'));
  const kinds = { 'your call': 'a choice left with the maintainer', 'waiting on you': 'a choice left with the maintainer', 'up to you': 'a choice left with the maintainer',
    'want me to': 'an offer or a question about the next step', 'should I': 'an offer or a question about the next step',
    'let me know': 'a hand-back asking to be told', 'tell me': 'a hand-back asking to be told', 'needs your input': 'a decision or input a report will carry' };
  for (const [phrase, kind] of Object.entries(kinds)) ok(`"${phrase}" gets the ${kind} wording`, rewordingFor(phrase).kind === kind);

  const SESSIONS = "I've asked the two other sessions that could own the uncommitted framework edits to commit them or tell me what they want.";
  const [sessions] = proseAskMatches(SESSIONS);
  ok('control: the sessions sentence matches on "tell me"', sessions && sessions.phrase === 'tell me', JSON.stringify(sessions));
  const SESSIONS_FIXED = "I've asked the two other sessions that could own the uncommitted framework edits to commit them or report what they want.";
  ok('the sessions sentence is reworded in its own words: "tell me" becomes "report"', rewriteSentence(SESSIONS, sessions.phrase) === SESSIONS_FIXED, rewriteSentence(SESSIONS, sessions.phrase));
  const SWAPS = [
    'The writer will tell me which view shows the rear.',
    'Let me know when the build lands.',
    'The reviewer will let me know what looks wrong.',
  ];
  for (const sentence of SWAPS) {
    const [m] = proseAskMatches(sentence);
    const fixed = m && rewriteSentence(sentence, m.phrase);
    ok(`a swapped sentence passes the matcher: ${fixed}`, Boolean(fixed) && proseAskMatches(fixed).length === 0 && fixed !== sentence, JSON.stringify(m));
  }
  ok('a phrase with no safe swap gets no rewrite', rewriteSentence('The next step is waiting on you.', 'waiting on you') === null);
  ok('a swap that would still match gets no rewrite', rewriteSentence('Tell me what to build, and say the word.', 'Tell me') === null);

  const d = adopted(false);
  const dir = tmpDir('prose-reword-');
  const file = join(dir, 't.jsonl');
  const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
  writeFileSync(file, [entry('user', 'Plan the harbour overlay.'), entry('assistant', [{ type: 'text', text: INCIDENT }])].join('\n'));
  const r = hook('prose-ask-gate.mjs', { hook_event_name: 'Stop', session_id: `rw${RUN}`, transcript_path: file }, d);
  ok('the gate still refuses the incident reply', r.code === 2 && r.out.includes('AskUserQuestion'));
  ok('the refusal prints the passing wording for the matched phrase', r.out.includes('If nothing waits on him and the sentence only describes') && r.out.includes(rewordingFor(match.phrase).example), r.out);
  ok('a sentence with no swap prints no concrete rewrite line', !r.out.includes(CONCRETE_LEAD), r.out);

  const sessionsFile = join(dir, 's.jsonl');
  writeFileSync(sessionsFile, [entry('user', 'Check who owns the framework edits.'), entry('assistant', [{ type: 'text', text: `Two sessions may own them.\n\n${SESSIONS}` }])].join('\n'));
  const s = hook('prose-ask-gate.mjs', { hook_event_name: 'Stop', session_id: `rs${RUN}`, transcript_path: sessionsFile }, d);
  ok('the gate still refuses the sessions reply', s.code === 2 && s.out.includes('"tell me"'), s.out);
  ok('the refusal prints the sentence with the phrase swapped, in its own words', s.out.includes(CONCRETE_LEAD) && s.out.includes(SESSIONS_FIXED), s.out);
} finally {
  cleanup();
}
done();
