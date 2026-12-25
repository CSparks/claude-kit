// Every event through the hooks module and the built Rust service, with its time; and a shell call that a swap of the service
// falls into. Needs `cargo build -p hook-service`; with KIT_TEST_PROFILE=release it runs, and times, the release build. At most
// two services at a time, all ended with the test. The shell commands are text: the test itself writes the file.

import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { ROOT, cleanup, git, project, reporter, tmpDir } from '../test-harness.mjs';
import { ENDS_ALONE, built, callTool, later, send, session, switchOff } from './test-session.mjs';

const { ok, done } = reporter('real-events');
const START_WAIT_MS = 20_000;
const TIMES = 15;
const SESSION = 'real-events';
const BUILT = built('hook-service');

const repo = project('required');
mkdirSync(join(repo, 'src'));
writeFileSync(join(repo, 'src', 'a.mjs'), 'export const a = 1;\n');
git(['add', '-A'], repo);
git(['commit', '-qm', 'x'], repo);

function machine() {
  const dir = tmpDir('kit-real-events-');
  const program = join(dir, basename(BUILT));
  copyFileSync(BUILT, program);
  const place = join(dir, 'lease');
  mkdirSync(place);
  return { place, program, env: {
    CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_HOOK_SERVICE_PROGRAM: program, CLAUDE_KIT_RUNTIME: join(dir, 'none'), CLAUDE_KIT_BUG_STORE: project('required', 'KIT'),
    CLAUDE_KIT_DB: join(dir, 'kit.sqlite'), CLAUDE_KIT_TURN_STATE: join(dir, 'state'), CLAUDE_KIT_HOLDERS_DIR: join(dir, 'holders'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'reap'),
    CLAUDE_KIT_NOW: '', KIT_HOOKS_CHECK_MS: '100', ...ENDS_ALONE,
  } };
}

const base = (name) => ({ hook_event_name: name, session_id: SESSION, transcript_path: join(repo, 'none.jsonl'), cwd: repo, permission_mode: 'default' });
const event = (name, more) => ({ ...base(name), ...more });
const bash = (id, command) => ({ tool: 'Bash', tool_use_id: id, command });
const bashDone = (id, command) => event('PostToolUse', { tool_name: 'Bash', tool_use_id: id, tool_input: { command }, tool_response: { stdout: '', stderr: '' } });

const EVENTS = [
  event('PostToolUse', { tool_name: 'Read', tool_use_id: 'r', tool_input: { file_path: join(repo, 'src', 'a.mjs') }, tool_response: {} }),
  event('PostToolUseFailure', { tool_name: 'Bash', tool_use_id: 'f', tool_input: { command: 'ls' }, error: 'exit 1', is_interrupt: false }),
  event('UserPromptSubmit', { prompt: 'Fix the lap counter.' }),
  event('PreCompact', { trigger: 'manual', custom_instructions: null }),
  event('SubagentStart', { agent_id: 'a1', agent_type: 'Explore' }),
  event('SubagentStop', { agent_id: 'a1', agent_type: 'Explore', stop_hook_active: false, agent_transcript_path: join(repo, 'none.jsonl') }),
  event('Stop', { stop_hook_active: false }),
];

async function timed(name, run) {
  const times = [];
  for (let i = 0; i < TIMES; i += 1) {
    const started = performance.now();
    await run(i);
    times.push(performance.now() - started);
  }
  times.sort((a, b) => a - b);
  console.log(`  ${name}: median ${times[TIMES >> 1].toFixed(1)} ms, slowest ${times.at(-1).toFixed(1)} ms`);
}

async function eachEvent({ $, runs, log }) {
  for (const e of EVENTS) {
    const { ran, answer } = await send(`classic.${e.hook_event_name}`, $, e);
    ok(`${e.hook_event_name} is answered by the service`, ran === 1 && answer && !answer.thrown && runs.length === 0 && !log.some((line) => line.startsWith('hook service: no hook')));
    await timed(e.hook_event_name, () => send(`classic.${e.hook_event_name}`, $, e));
  }
  await timed('PreToolUse', (i) => callTool($, bash(`t${i}`, 'ls')));
  const refused = await callTool($, bash('refused', 'git checkout -b other'));
  const passed = await callTool($, bash('passed', 'git status'));
  const lines = log.length;
  const unread = await send('classic.Stop', $, event('Stop', { cwd: 'nowhere' }));
  ok('a Stop the service cannot read ends the turn and is told', unread.ran === 1 && !unread.answer.block && log.slice(lines).some((line) => /no hook of this Stop event ran.*names no working directory/s.test(line)));
  ok('PreToolUse is judged by the service', refused.ran === 0 && /BLOCKED/.test(refused.answer.deny) && passed.ran === 1 && runs.length === 0);
}

const STARTS = ['startup', 'resume', 'clear', 'compact'];
const TOLD = [['the standing rules', /^=== STANDING RULES/m], ['the briefing', /^=== PROJECT ORIENTATION/m]];
const DIGEST = /^GATE DIGEST/m;

async function sessionStart({ $, runs, log }) {
  for (const source of STARTS) {
    runs.length = 0;
    const lines = log.length;
    const { ran, answer } = await send('classic.SessionStart', $, event('SessionStart', { source }));
    const text = [answer.additionalContext ?? []].flat().join('\n');
    for (const [what, words] of TOLD) ok(`SessionStart, ${source}: ${what} reach the agent`, words.test(text));
    ok(`SessionStart, ${source}: the gate digest ${source === 'compact' ? 'reaches the agent' : 'is for a compaction only'}`, DIGEST.test(text) === (source === 'compact'));
    ok(`SessionStart, ${source}: the session goes on, no program is started, no hook is missing`, ran === 1 && runs.length === 0 && !log.slice(lines).some((line) => /no hook of this/.test(line)));
    await timed(`SessionStart, ${source}`, () => send('classic.SessionStart', $, event('SessionStart', { source })));
  }
}

const HAND_WRITE = /HAND WRITE[^]*src\/a\.mjs/;

/** The service that saw a call begin is the only one that can say what the call changed. */
async function acrossASwap({ $, runs }, { place, program }) {
  const lease = () => JSON.parse(readFileSync(join(place, 'service.json'), 'utf8'));
  const command = 'node scratch.js';
  const before = await callTool($, bash('long', command));
  const first = lease();
  writeFileSync(join(repo, 'src', 'a.mjs'), 'export const a = 2;\n');
  const swapped = await $.process.run([program, '--root', ROOT, '--restart']);
  runs.length = 0;
  ok('another service has the lease', swapped.exitCode === 0 && lease().token !== first.token);
  const { answer } = await send('classic.PostToolUse', $, bashDone('long', command));
  ok('a shell call that a swap falls into: its write is seen and told to the agent', before.ran === 1 && HAND_WRITE.test(answer.block ?? '') && runs.length === 0);
  await callTool($, bash('next', command));
  const next = await send('classic.PostToolUse', $, bashDone('next', command));
  ok('the next call, wholly with the new one, is not blamed for it', !next.answer.block && runs.length === 0);
}

try {
  if (BUILT) {
    const here = machine();
    const one = session({ env: here.env, id: SESSION, cwd: repo });
    try {
      await send('session.start', one.$, {});
      for (let waited = 0; waited < START_WAIT_MS && !existsSync(join(here.place, 'service.json')); waited += 50) await later(50);
      one.runs.length = 0;
      await eachEvent(one);
      await acrossASwap(one, here);
      await sessionStart(one);
    } finally {
      ok('the services end', await switchOff(here.place));
    }
  } else {
    console.log('  not run: no built hook-service');
  }
} finally {
  cleanup();
}
done();
