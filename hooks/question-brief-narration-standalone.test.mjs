// question-brief audit, narration-only summary (KIT-T1747): a summary stored only as a narration copy passes when the
// dialog stands alone (question-standalone passes); a zero-word summary, a short reply-text summary and a narration copy
// above a dialog that does not stand alone still fail.
// Run: node hooks/question-brief-narration-standalone.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, reporter, tmpDir } from './test-harness.mjs';
import { auditAsk } from './question-audit-harness.mjs';
import { SHORT_QUESTIONS } from './question-brief-real-fixtures.mjs';
import { standaloneProblems } from './lib/question-standalone.mjs';

const { ok, done } = reporter('question-brief-narration-standalone');
const dir = tmpDir('question-brief-narration-standalone-');
const repoDir = adopted(false);
const CALL_ID = 'toolu_01STAND';
const SETTLED = 'In the last session you were on a bill of work. Tell me where it stands.';
const NARRATION_WORDS = 42;

let n = 0;
const entry = (type, content) => JSON.stringify({ type, message: { role: type, content } });
const signature = (mark) => Buffer.concat([Buffer.from([8, 4, 18, 32]), Buffer.from(`B\t${mark}`), Buffer.from('payload')]).toString('base64');
const text = (value) => ({ type: 'text', text: value });
const narration = (value) => ({ type: 'thinking', thinking: value, signature: signature('narration') });
const call = { type: 'tool_use', id: CALL_ID, name: 'AskUserQuestion', input: {} };
const reply = (...blocks) => blocks.map((block) => entry('assistant', [block]));
const words = (count) => Array.from({ length: count }, (_, i) => `w${i}`).join(' ');
const transcript = (...lines) => {
  const file = join(dir, `t${n++}.jsonl`);
  writeFileSync(file, lines.flat().join('\n'));
  return file;
};

const STANDALONE_QUESTIONS = [{
  question: 'Should the Song mode loader keep the old ensemble tracks when a project opens?',
  header: 'Loader',
  multiSelect: false,
  options: [
    { label: '(Recommended) Keep them', description: 'Opening "Night shift" keeps all 12 ensemble tracks, so no saved arrangement changes.' },
    { label: 'Drop them', description: 'Opening "Night shift" removes the 12 ensemble tracks, for example freeing 3 MB of memory.' },
  ],
}];

const ask = (file, questions) => auditAsk({ tool_name: 'AskUserQuestion', tool_use_id: CALL_ID, tool_input: { questions }, transcript_path: file }, repoDir);

try {
  ok('fixture: the standalone questionnaire passes question-standalone', standaloneProblems(STANDALONE_QUESTIONS).length === 0);
  ok('fixture: the short questionnaire fails question-standalone', standaloneProblems(SHORT_QUESTIONS).length > 0);

  const passed = ask(transcript(entry('user', SETTLED), reply(narration(words(NARRATION_WORDS)), call)), STANDALONE_QUESTIONS);
  ok('a 42-word narration-only summary above a standalone dialog passes', passed.code === 0, passed.out);

  const empty = ask(transcript(entry('user', SETTLED), reply(call)), STANDALONE_QUESTIONS);
  ok('a 0-word summary above a standalone dialog still fails', empty.code === 2 && empty.out.includes('PROCESS FAILURE'), empty.out);

  const emptyNarration = ask(transcript(entry('user', SETTLED), reply(narration(''), call)), STANDALONE_QUESTIONS);
  ok('an empty narration block above a standalone dialog still fails', emptyNarration.code === 2, emptyNarration.out);

  const shortText = ask(transcript(entry('user', SETTLED), reply(text(words(12)), call)), STANDALONE_QUESTIONS);
  ok('12 words of reply text above a standalone dialog still fail', shortText.code === 2 && shortText.out.includes('PROCESS FAILURE'), shortText.out);

  const loose = ask(transcript(entry('user', SETTLED), reply(narration(words(NARRATION_WORDS)), call)), SHORT_QUESTIONS);
  ok('a narration-only summary above a dialog that does not stand alone still fails', loose.code === 2 && loose.out.includes('stored only as a narration copy'), loose.out);

  const fullText = ask(transcript(entry('user', SETTLED), reply(text(words(NARRATION_WORDS)), call)), STANDALONE_QUESTIONS);
  ok('control: 42 words of reply text pass', fullText.code === 0, fullText.out);
} finally {
  cleanup();
}

done();
