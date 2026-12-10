// prose-ask rewording (KIT-T1883): the prose-ask refusal prints, for the phrase it matched, a wording that passes when the
// sentence only describes; every printed wording passes the matcher, and the gate itself refuses exactly as before.
// Run: node hooks/prose-ask-rewording.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { proseAskMatches } from './lib/prose-ask.mjs';
import { REWORDINGS, rewordingFor } from './lib/prose-ask-rewording.mjs';

const { ok, done } = reporter('prose-ask-rewording');
const RUN = `${process.pid}-${Date.now()}`;
const INCIDENT = 'Dispatched the planner.\n\n- **Questions:** it brings back anything that needs your decision, with options.';

try {
  for (const r of REWORDINGS) ok(`the ${r.kind} wording passes the matcher: ${r.example}`, proseAskMatches(r.example).length === 0);

  const [match] = proseAskMatches(INCIDENT);
  ok('control: the incident sentence still matches, on "needs your decision"', match && /needs your decision/i.test(match.phrase));
  ok('the incident phrase gets the report wording', rewordingFor(match.phrase).example.includes('lists any open questions in its report'));
  const kinds = { 'your call': 'a choice left with the maintainer', 'waiting on you': 'a choice left with the maintainer', 'up to you': 'a choice left with the maintainer',
    'want me to': 'an offer or a question about the next step', 'should I': 'an offer or a question about the next step',
    'let me know': 'a hand-back asking to be told', 'tell me': 'a hand-back asking to be told', 'needs your input': 'a decision or input a report will carry' };
  for (const [phrase, kind] of Object.entries(kinds)) ok(`"${phrase}" gets the ${kind} wording`, rewordingFor(phrase).kind === kind);

  const d = adopted(false);
  const dir = tmpDir('prose-reword-');
  const file = join(dir, 't.jsonl');
  const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
  writeFileSync(file, [entry('user', 'Plan the harbour overlay.'), entry('assistant', [{ type: 'text', text: INCIDENT }])].join('\n'));
  const r = hook('prose-ask-gate.mjs', { hook_event_name: 'Stop', session_id: `rw${RUN}`, transcript_path: file }, d);
  ok('the gate still refuses the incident reply', r.code === 2 && r.out.includes('AskUserQuestion'));
  ok('the refusal prints the passing wording for the matched phrase', r.out.includes('If nothing waits on him and the sentence only describes') && r.out.includes(rewordingFor(match.phrase).example), r.out);
} finally {
  cleanup();
}
done();
