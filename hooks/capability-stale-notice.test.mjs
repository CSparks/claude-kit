// capability-stale-notice (KIT-T1875): from two days before the capability table's limit a prompt tells the maintainer
// (systemMessage) and the session (additionalContext, with today's tags and the steps) that dispatches will stop, once per
// session; past the limit it says so once more; a fresh table and a subagent hear nothing; a dispatch-time warning does
// not silence it. Run: node hooks/capability-stale-notice.test.mjs

import { cleanup, fixtureKit, hook, isoDaysAgo, project, reporter, tmpDir } from './test-harness.mjs';
import { isRider, ridersFor, mergeStdout } from './legacy/lib/riders.mjs';
import { STALE_WARN_LEAD_DAYS, staleWarning } from './lib/capability-stale.mjs';
import { localDate } from '../scripts/local-date.mjs';
import { gitRoot } from './lib.mjs';

const { ok, done } = reporter('capability-stale-notice');
const REFRESH_DAYS = 7;
const state = tmpDir('cap-notice-state-');
process.env.CLAUDE_KIT_TURN_STATE = state;
const TODAY = localDate(new Date());

const kitAt = (days) => fixtureKit(isoDaysAgo(days));
const prompt = (repo, session, kit, extra = {}) => hook('capability-stale-notice.mjs', { hook_event_name: 'UserPromptSubmit', session_id: session, prompt: 'carry on', ...extra }, repo, { CLAUDE_KIT_TURN_STATE: state, CLAUDE_KIT_LADDER_ROOT: kit });
const parse = (r) => { try { return JSON.parse(r.out.trim()); } catch { return {}; } };
const rootOf = (dir) => { const here = process.cwd(); process.chdir(dir); try { return gitRoot(); } finally { process.chdir(here); } };

try {
  ok('the notice rides the prompt carrier every open session already runs', isRider('capability-stale-notice.mjs') && ridersFor('UserPromptSubmit', 'capture-prompt.mjs').some((r) => r.script === 'capability-stale-notice.mjs'));
  const repo = project('cap-notice');

  ok('a fresh table says nothing', prompt(repo, 'S0', kitAt(0)).out.trim() === '');
  ok('a table one day short of the warning says nothing', prompt(repo, 'S0', kitAt(REFRESH_DAYS - STALE_WARN_LEAD_DAYS - 1)).out.trim() === '');

  const near = kitAt(REFRESH_DAYS - STALE_WARN_LEAD_DAYS);
  const first = parse(prompt(repo, 'S1', near));
  const chris = first.systemMessage || '';
  const context = first.hookSpecificOutput?.additionalContext || '';
  ok('two days before the limit Chris is told the day dispatches stop and that the reassessment needs a signed bill', /^Model table due: from \d{4}-\d{2}-\d{2} every agent dispatch is refused/.test(chris) && /signed bill of work/.test(chris), chris);
  ok('Chris\'s line carries no ticket or decision ids', !/\b[A-Z]{2,4}-[TD]\d+\b/.test(chris), chris);
  ok('the session gets today\'s tag, the paste-ready paths and the steps', context.includes(`[model-refresh: ${TODAY}]`) && context.includes('[paths: research/, .ai/decisions/, .ai/config.yml, .ai/model-lineup.json]') && /model-refresh\.mjs \(it refuses to run until that note exists\)/.test(context), context);
  ok('the same session is told once', prompt(repo, 'S1', near).out.trim() === '');
  ok('another session is told too', /Model table due/.test(parse(prompt(repo, 'S2', near)).systemMessage || ''));

  process.env.CLAUDE_KIT_LADDER_ROOT = near;
  staleWarning({ sessionId: 'S3', root: rootOf(repo) });
  ok('a dispatch-time warning in a session does not silence the prompt notice', /Model table due/.test(parse(prompt(repo, 'S3', near)).systemMessage || ''));

  const stale = kitAt(REFRESH_DAYS + 1);
  const over = parse(prompt(repo, 'S2', stale));
  ok('past the limit the same session is told once more, that dispatches are refused now', /^Model table out of date: every agent dispatch is refused/.test(over.systemMessage || ''), over.systemMessage);
  ok('a subagent prompt is never told', prompt(repo, 'S4', stale, { agent_id: 'a1' }).out.trim() === '');

  const uat = JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: 'UAT HANDOFF DUE' } });
  const both = JSON.parse(mergeStdout([uat, prompt(repo, 'S5', near).out]));
  ok('with the UAT notice on the same prompt both reach the session and Chris\'s line survives the merge', /UAT HANDOFF DUE/.test(both.hookSpecificOutput.additionalContext) && /capability table: Model table due/.test(both.hookSpecificOutput.additionalContext) && /^Model table due/.test(both.systemMessage || ''), JSON.stringify(both));
} finally {
  cleanup();
}
done();
