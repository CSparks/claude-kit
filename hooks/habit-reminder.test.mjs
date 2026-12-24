// habit-reminder (KIT-T1720): a session refused twice by the same read or write check is told the habit's replacement on
// its next prompt, once per further refusal, and no other session is.
// Run: node hooks/habit-reminder.test.mjs

import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { adopted, cleanup, ENV, HOOKS, hook, identify, reporter, ROOT, tmpDir } from './test-harness.mjs';
import { HABITS } from './lib/refused-habits.mjs';
import { ridersFor } from './lib/riders.mjs';

const { ok, done } = reporter('habit-reminder');
const GATE = 'habit-reminder-notice.mjs';
const RUN = `${process.pid}-${Date.now()}`;
const home = tmpDir('habit-home-');
process.env.CLAUDE_HOME = home;
const { readEvents, recordBlock } = await import('./lib/gate-strictness.mjs');

try {
  const repo = identify(adopted(false));
  const session = `habit-${RUN}`;
  const refuse = (check, extra = {}) => recordBlock({ session, check, project: 'p', line: 'BLOCKED: x', ...extra });
  const prompt = (id = session, extra = {}) => hook(GATE, { hook_event_name: 'UserPromptSubmit', session_id: id, prompt: 'go on', ...extra }, repo, { CLAUDE_HOME: home }).out;
  const told = (out) => (out ? JSON.parse(out).hookSpecificOutput.additionalContext : '');

  refuse('one-file-search');
  ok('no line after one refusal', prompt() === '');
  refuse('one-file-search');
  ok('another session gets no line', prompt(`other-${RUN}`) === '');
  ok('a subagent gets no line', prompt(session, { agent_id: 'a1b2c3d4e5f6a7b8c' }) === '');
  const line = told(prompt());
  ok('the line after two names the check, the count and the start-up wording', line === `Refused 2 times this session by one-file-search. ${HABITS['one-file-search']}.`);
  ok('once only: the next prompt carries no line', prompt() === '');
  refuse('one-file-search');
  ok('one line again after a further refusal', told(prompt()).startsWith('Refused 3 times') && prompt() === '');

  refuse('store-grep', { agent: 'a1b2c3d4e5f6a7b8c' });
  refuse('store-grep', { agent: 'a1b2c3d4e5f6a7b8c' });
  refuse('magic-numbers');
  refuse('magic-numbers');
  ok('a subagent\'s refusals and a check with no read or write habit add no line', prompt() === '');

  const orientation = hook('orient.mjs', {}, repo, { CLAUDE_KIT_RULES_APART: '1' }).out;
  ok('the orientation prints the same wording for every check',Object.values(HABITS).every((h) => orientation.includes(h)));

  // The machine registry and the adoption ledger have their read forms before the first call (KIT-T2157).
  ok('the orientation says a command naming the machine registry carries no script', /machine registry[^\n]*Read tool[^\n]*no heredoc/.test(orientation));
  ok('the orientation gives the ledger row a read form', /CHOICES\.toml[^\n]*q code <crate> --dir[^\n]*never sed -n/.test(orientation));
  ok('the orientation says a work-store item changes by its command', /t notes[^\n]*t edit[^\n]*never Edit or Write/.test(orientation));
  const registry = `reg-${RUN}`;
  refuse('registry-guard', { session: registry });
  refuse('registry-guard', { session: registry });
  ok('two registry-guard refusals draw its line', told(prompt(registry)).startsWith('Refused 2 times this session by registry-guard.'));

  // The launcher records the refusing agent, so a subagent's habit never reaches the main thread's prompt.
  const sid = `launch-${RUN}`;
  spawnSync(process.execPath, [join(HOOKS, 'compat-run.mjs'), 'query-gate.mjs'], {
    cwd: repo, encoding: 'utf8', env: { ...ENV, CLAUDE_HOME: home, CLAUDE_KIT_LIVE: '1', CLAUDE_PLUGIN_ROOT: ROOT },
    input: JSON.stringify({ cwd: repo, session_id: sid, agent_id: 'a1b2c3d4e5f6a7b8c', hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'grep -rn physics .ai/decisions/' } }),
  });
  const recorded = readEvents().find((e) => e.session === sid);
  ok('a launcher refusal is recorded with its check and agent', recorded?.check === 'store-grep' && recorded?.agent === 'a1b2c3d4e5f6a7b8c');

  // source-discovery is a habit too: the main thread is reminded of it.
  const searcher = `tree-${RUN}`;
  refuse('source-discovery', { session: searcher });
  refuse('source-discovery', { session: searcher });
  ok('two source-discovery refusals draw its line', told(prompt(searcher)) === `Refused 2 times this session by source-discovery. ${HABITS['source-discovery']}.`);

  // A subagent gets no prompt: its second refusal by a check leads with the habit, through the launcher.
  const run = `agent-${RUN}`;
  const grepTool = (agent) => spawnSync(process.execPath, [join(HOOKS, 'compat-run.mjs'), 'query-gate.mjs'], {
    cwd: repo, encoding: 'utf8', env: { ...ENV, CLAUDE_HOME: home, CLAUDE_KIT_LIVE: '1', CLAUDE_PLUGIN_ROOT: ROOT },
    input: JSON.stringify({ cwd: repo, session_id: run, ...(agent ? { agent_id: agent } : {}), hook_event_name: 'PreToolUse', tool_name: 'Grep', tool_input: { pattern: 'fn physics', path: join(repo, 'src') } }),
  });
  const habit = `${HABITS['source-discovery']}.`;
  const first = grepTool('a1b2c3d4e5f6a7b8c');
  const second = grepTool('a1b2c3d4e5f6a7b8c');
  ok('the first refusal of a subagent carries no lead', first.status === 2 && !first.stderr.startsWith(habit));
  ok('its second by the same check leads with the habit', second.status === 2 && second.stderr.startsWith(`${habit}\n`));
  ok('another subagent\'s first refusal carries none', !grepTool('b1b2c3d4e5f6a7b8c').stderr.startsWith(habit));
  grepTool('');
  ok('the main thread\'s repeat refusal carries none: it has the prompt line', !grepTool('').stderr.startsWith(habit));

  ok('wiring: rides the prompt hook every open session already runs', ridersFor('UserPromptSubmit', 'capture-prompt.mjs').some((r) => r.script === GATE));
} finally {
  cleanup();
}

done();
