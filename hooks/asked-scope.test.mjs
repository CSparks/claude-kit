// asked-scope (KIT-T1873): an answer to a question is announced only in the session that asked it; every other answer stays on
// the answers page. A record with no session id falls back to its project. Run: node hooks/asked-scope.test.mjs

import { ENV, adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { addQuestion, answerQuestion, askedDir, unannounced } from './lib/asked-store.mjs';
import { answersLine } from './lib/asked-notice.mjs';

const { ok, done } = reporter('asked-scope');
const RUN = `${process.pid}-${Date.now()}`;
const NOW = Date.parse('2026-12-09T12:00:00.000Z');
const ANSWERED_AT = '2026-12-09T11:00:00.000Z';
const ids = (records) => records.map((r) => r.id).sort().join();

try {
  const fixture = tmpDir('asked-scope-');
  const ask = (session, project, words) => addQuestion(fixture, { project, session, words, message: words, at: '2026-12-09T10:00:00.000Z' });
  const v100 = ask('s-v100', 'road-generator', 'Is the V100 enough for the census?');
  const compression = ask('s-compress', 'road-generator', 'Does the pits compression keep the ramps?');
  const mine = ask('s-mine', 'road-generator', 'Why is the east bend dropped?');
  const noId = ask('', 'kit-docs', 'Where do the docs page live?');
  const unanswered = ask('s-mine', 'road-generator', 'Is the second lane wired?');
  for (const r of [v100, compression, mine, noId]) answerQuestion(fixture, r.id, { text: `Answer to ${r.words}`, at: ANSWERED_AT });

  const seenBy = (session, project) => unannounced(fixture, { session, project, now: NOW });
  ok('scope: a session is told only the answers to its own questions, never those asked in another session of the same project', ids(seenBy('s-mine', 'road-generator')) === mine.id);
  ok('scope: the V100 session and the compression session each see only their own answer', ids(seenBy('s-v100', 'road-generator')) === v100.id && ids(seenBy('s-compress', 'road-generator')) === compression.id);
  ok('scope: a session that asked nothing is told nothing', seenBy('s-none', 'road-generator').length === 0);
  ok('scope: a question with no answer is never announced', !seenBy('s-mine', 'road-generator').some((r) => r.id === unanswered.id));
  ok('scope: a record with no session id is announced to a session of its project and to no other project', ids(seenBy('s-any', 'kit-docs')) === noId.id && seenBy('s-any', 'road-generator').every((r) => r.id !== noId.id));
  ok('scope: the reply line carries only that session\'s answer', (() => { const line = answersLine(seenBy('s-v100', 'road-generator'), 'http://127.0.0.1:4319/questions'); return line.includes('V100') && !line.includes('compression') && !line.includes('east bend'); })());

  const repoDir = adopted(false);
  const store = askedDir(ENV.CLAUDE_HOME);
  const project = (await import('./lib/project-name.mjs')).projectNameFor(repoDir);
  const now = Date.now();
  const sidA = `scope-a-${RUN}`;
  const sidB = `scope-b-${RUN}`;
  const askedA = addQuestion(store, { project, session: sidA, words: 'Why is the lane narrow?', message: 'Why is the lane narrow?', at: new Date(now - 60000).toISOString() });
  const askedB = addQuestion(store, { project, session: sidB, words: 'Why is the lamp dark?', message: 'Why is the lamp dark?', at: new Date(now - 60000).toISOString() });
  answerQuestion(store, askedA.id, { text: 'The kerb takes a metre.', at: new Date(now - 30000).toISOString() });
  answerQuestion(store, askedB.id, { text: 'The bulb has no emitter.', at: new Date(now - 30000).toISOString() });
  const prompt = (session) => hook('asked-capture.mjs', { hook_event_name: 'UserPromptSubmit', session_id: session, cwd: repoDir, prompt: 'Push it, then tell me the sha.' }, repoDir);
  const context = (r) => { try { return JSON.parse(r.out).hookSpecificOutput.additionalContext; } catch { return ''; } };
  const a = context(prompt(sidA));
  const b = context(prompt(sidB));
  ok('hook: session A opens its reply with its own answer only', a.includes('The kerb takes a metre.') && !a.includes('The bulb has no emitter.'));
  ok('hook: session B opens its reply with its own answer only', b.includes('The bulb has no emitter.') && !b.includes('The kerb takes a metre.'));
  ok('hook: an announced answer is not repeated to its own session', context(prompt(sidA)) === '' && context(prompt(sidB)) === '');
} finally {
  cleanup();
}

done();
