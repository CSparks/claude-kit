// uat-due-notice (KIT-T1875): from UAT_WARN_HOURS before the uat-day limit a prompt tells the session its UAT handoff is due,
// once per session, before the Stop check blocks; past the limit it says overdue once more; under the warning nothing.
// Run: node hooks/uat-due-notice.test.mjs

import { cleanup, hook, project, reporter, tmpDir } from '../test-harness.mjs';
import { gitRoot } from '../lib.mjs';
import { UAT_LIMIT_HOURS, UAT_WARN_HOURS, dueLine, noteActivity } from '../lib/uat-day.mjs';
import { isRider, ridersFor } from './lib/riders.mjs';

const { ok, done } = reporter('uat-due-notice');
const HOUR = 3600000;
const BEAT = 10 * 60000;
const state = tmpDir('uat-due-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const env = { CLAUDE_KIT_TURN_STATE: state };

const rootOf = (dir) => { const here = process.cwd(); process.chdir(dir); try { return gitRoot(); } finally { process.chdir(here); } };
const START = Date.UTC(2026, 11, 8, 9, 0, 0);
let clock = START;
const work = (root, hours) => { for (const end = clock + hours * HOUR; clock < end;) { clock += BEAT; noteActivity(root, clock); } };
const prompt = (repo, session) => hook('uat-due-notice.mjs', { hook_event_name: 'UserPromptSubmit', session_id: session, prompt: 'carry on' }, repo, env);
const context = (r) => { try { return JSON.parse(r.out.trim()).hookSpecificOutput.additionalContext; } catch { return ''; } };

try {
  ok('the notice rides the prompt carrier every open session already runs', isRider('uat-due-notice.mjs') && ridersFor('UserPromptSubmit', 'capture-prompt.mjs').some((r) => r.script === 'uat-due-notice.mjs'));
  const repo = project('due');
  const root = rootOf(repo);
  noteActivity(root, clock);
  work(root, UAT_LIMIT_HOURS - UAT_WARN_HOURS - 2);
  ok('well under the limit nothing is said', dueLine(root) === '' && context(prompt(repo, 'S1')) === '');
  work(root, 3);
  const first = context(prompt(repo, 'S1'));
  ok(`from ${UAT_WARN_HOURS} h before the limit the prompt says the handoff is due and how to record it`, /UAT HANDOFF DUE/.test(first) && /t uat --run/.test(first), first);
  ok('the same session is told once', context(prompt(repo, 'S1')) === '');
  ok('another session is told too', /UAT HANDOFF DUE/.test(context(prompt(repo, 'S2'))));
  work(root, UAT_WARN_HOURS);
  ok('past the limit the session is told once more, as overdue', /UAT HANDOFF OVERDUE/.test(context(prompt(repo, 'S2'))));
  ok('a subagent prompt is never told', context(hook('uat-due-notice.mjs', { hook_event_name: 'UserPromptSubmit', session_id: 'S3', agent_id: 'a1', prompt: 'x' }, repo, env)) === '');
} finally {
  cleanup();
}
done();
