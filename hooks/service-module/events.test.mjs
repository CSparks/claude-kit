// Every event through the hooks module: which part of the service's answer reaches whom, what the payload says of the agent, what
// happens without an answer and when the person stops the turn. The answers come from a service of this process.
//
//   node hooks/service-module/events.test.mjs    starts no program; ends in a few seconds

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, project, reporter, tmpDir } from '../test-harness.mjs';
import { callTool, later, send, session, standIn } from './test-session.mjs';

const { ok, done } = reporter('events');
/** Far below what an unanswered event would wait for a service. */
const AT_ONCE_MS = 2_000;
const STOP_AFTER_MS = 200;
const OTHER_EVENTS = ['PostToolUse', 'PostToolUseFailure', 'UserPromptSubmit', 'SessionStart', 'PreCompact', 'SubagentStart', 'SubagentStop', 'Stop'];
const cwd = project('required');
const PASS = { status: 0, stdout: '', stderr: '' };
const refusal = (text) => ({ ...PASS, status: 2, stderr: text });
const document = (value) => ({ ...PASS, stdout: JSON.stringify(value) });
const bash = (more) => ({ tool: 'Bash', tool_use_id: 'b1', command: 'ls', ...more });
const event = (name, more) => ({ hook_event_name: name, session_id: 'events', cwd, transcript_path: join(cwd, 's.jsonl'), tool_name: 'Bash', tool_use_id: 'b1', ...more });

function machine(lease) {
  const place = join(tmpDir('kit-events-'), 'lease');
  mkdirSync(place);
  if (lease) writeFileSync(join(place, 'service.json'), JSON.stringify(lease));
  return { place, env: { CLAUDE_KIT_HOOK_SERVICE_DIR: place, CLAUDE_KIT_RUNTIME: join(place, 'none') } };
}

/** A session whose service gives `state.answer` and keeps the payloads it got. */
async function answered(more = {}) {
  const state = { answer: PASS, got: [] };
  const service = await standIn((asked, _, reply, body) => {
    if (asked.url === '/health') return reply({ pid: 1 });
    state.got.push(JSON.parse(body).payload);
    return reply(state.answer);
  });
  return { ...session({ env: machine(service.lease).env, id: 'events', cwd, ...more }), state, close: service.close };
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

async function theAnswerOfEachEvent() {
  const { $, log, debug, state, close } = await answered();
  const ask = async (name, answer, below) => { state.answer = answer; return (await send(`classic.${name}`, $, event(name), below && (async () => below))).answer; };

  for (const name of OTHER_EVENTS) ok(`${name}: a refusal is the event's block`, same(await ask(name, refusal('BLOCKED: no')), { block: 'BLOCKED: no' }));
  const said = document({ hookSpecificOutput: { additionalContext: 'c' } });
  for (const name of ['PostToolUse', 'PostToolUseFailure', 'UserPromptSubmit', 'SessionStart', 'SubagentStart']) {
    ok(`${name}: a text for the agent joins that of the other hooks`, same(await ask(name, said, { additionalContext: ['theirs'] }), { additionalContext: ['theirs', 'c'] }));
  }
  log.length = 0;
  ok('PreCompact: a text has no way to the agent and is shown to the person', same(await ask('PreCompact', { ...PASS, stdout: 'save it\n' }), {}) && log.join() === 'save it');
  for (const name of ['SubagentStop', 'Stop']) {
    debug.length = 0;
    ok(`${name}: a text for the agent has no way there and is kept in the debug log`, same(await ask(name, said), {}) && debug.join() === 'c');
  }
  const plain = { ...PASS, stdout: 'plain\n' };
  for (const name of ['SessionStart', 'UserPromptSubmit']) ok(`${name}: plain output reaches the agent`, same(await ask(name, plain), { additionalContext: ['plain'] }));
  debug.length = 0;
  ok('PostToolUse: plain output does not', same(await ask('PostToolUse', plain), {}) && debug.join() === 'plain');

  log.length = 0;
  await ask('Stop', { ...document({ systemMessage: 'for the person' }), stderr: 'a warning\nhook service: x passed its limit; failing open\n' });
  ok('a message to the person and what the service says of itself are in the transcript, a warning is not', same(log, ['for the person', 'hook service: x passed its limit; failing open']));
  log.length = 0;
  ok('a run that crashed lets the event go on and is told', same(await ask('Stop', { ...PASS, status: 1, stderr: 'boom' }), {}) && log.join() === 'boom');
  ok('an answer that ends the session does', same(await ask('PostToolUse', document({ continue: false, stopReason: 'enough' })), { preventContinuation: true, stopReason: 'enough' }));
  ok('a refusal joins one of the hooks beneath', (await ask('Stop', refusal('ours'), { block: 'theirs' })).block === 'ours\ntheirs');
  close();
}

async function theAnswerToACall() {
  const { $, state, close } = await answered();
  state.answer = refusal('BLOCKED: no');
  const refused = await callTool($, bash());
  ok('PreToolUse: a refusal denies the call', refused.ran === 0 && refused.answer.deny === 'BLOCKED: no');
  state.answer = document({ hookSpecificOutput: { updatedInput: { command: 'wrapped', timeout: 5 }, additionalContext: 'c' } });
  let [beneath, toolGot] = [];
  const changed = await callTool($, bash(), { below: async (e) => { beneath = e; return { ask: 'theirs' }; }, tool: async (e) => { toolGot = e; return {}; } });
  ok('PreToolUse: changed input reaches the tool and the hooks beneath, whose own answer stands', toolGot.command === 'wrapped' && toolGot.timeout === 5 && beneath.command === 'wrapped'
    && same(changed.classic, { ask: 'theirs', updatedInput: { command: 'wrapped', timeout: 5 }, additionalContext: ['c'] }));
  close();
}

async function whoseCallItIs() {
  const dir = tmpDir('kit-events-transcripts-');
  const transcriptPath = join(dir, 'events.jsonl');
  mkdirSync(join(dir, 'events', 'subagents'), { recursive: true });
  writeFileSync(join(dir, 'events', 'subagents', 'agent-resumed.meta.json'), JSON.stringify({ agentType: 'claude-kit:patch-worker' }));
  const { $, state, close } = await answered({ transcriptPath });
  const payload = async (more) => { await callTool($, bash(more)); return state.got.at(-1); };

  const main = await payload();
  ok('the payload is that of a command hook', same(main, {
    session_id: 'events', transcript_path: transcriptPath, cwd, hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'ls' }, tool_use_id: 'b1',
  }));
  await send('classic.SubagentStart', $, event('SubagentStart', { agent_id: 'told', agent_type: 'Explore' }));
  const [told, resumed, unknown] = [await payload({ agentId: 'told' }), await payload({ agentId: 'resumed' }), await payload({ agentId: 'nobody' })];
  ok('an agent\'s call names the agent and the type its start named', told.agent_id === 'told' && told.agent_type === 'Explore' && !('agentId' in told.tool_input));
  ok('one that was there before the module has the type of its record', resumed.agent_id === 'resumed' && resumed.agent_type === 'claude-kit:patch-worker');
  ok('one nothing is known of has no type', unknown.agent_id === 'nobody' && !('agent_type' in unknown));

  const before = state.got.length;
  const alone = await send('classic.PreToolUse', $, bash({ tool_use_id: 'stray' }));
  ok('a call nobody named an agent for is refused, not taken for the main thread\'s', alone.ran === 0 && /which agent makes this call/.test(alone.answer.deny) && state.got.length === before);

  await callTool($, { tool: 'WebFetch', tool_use_id: 'w', url: 'x' });
  await send('classic.PostToolUseFailure', $, event('PostToolUseFailure', { tool_name: 'Read' }));
  ok('a tool no hook is wired to is not sent', state.got.length === before);
  close();
}

async function withoutAnAnswer() {
  const { $, log } = session({ env: machine().env, id: 'events', cwd, root: tmpDir('kit-events-none-') });
  const call = await callTool($, bash());
  ok('no answer: a tool call is refused', call.ran === 0 && /check-id hook-service/.test(call.answer.deny));
  for (const name of OTHER_EVENTS) {
    log.length = 0;
    const { answer, ran } = await send(`classic.${name}`, $, event(name));
    ok(`no answer: ${name} goes on and the transcript says so`, ran === 1 && same(answer, {}) && log.some((line) => line.includes(`no hook of this ${name} event ran`)));
  }
  const unread = await answered();
  unread.state.answer = refusal('BLOCKED: the hook service could not read this Stop event (check-id hook-input): x.');
  const stop = await send('classic.Stop', unread.$, event('Stop'));
  ok('a Stop the service could not read ends the turn, and the transcript says so', stop.ran === 1 && same(stop.answer, {}) && /no hook of this Stop event ran/.test(unread.log.join()));
  ok('a call it could not read is refused', (await callTool(unread.$, bash())).ran === 0);
  unread.close();
}

/** `$` whose service never answers, stopped after a moment. */
async function stoppedIn(name, place, isWaiting) {
  const { $, runs, log } = session({ env: place.env, id: 'events', cwd });
  for (const at of ['PreToolUse', 'Stop']) {
    const stop = new AbortController();
    const started = performance.now();
    const running = at === 'Stop' ? send('classic.Stop', $, event('Stop'), undefined, stop.signal) : callTool($, bash(), { signal: stop.signal });
    for (const until = Date.now() + AT_ONCE_MS; !isWaiting() && Date.now() < until;) await later(5);
    await later(STOP_AFTER_MS);
    stop.abort();
    const { ran, answer } = await running;
    const ms = Math.round(performance.now() - started);
    ok(`${name}: a stopped ${at} ends at once (${ms} ms)`, ms < STOP_AFTER_MS + AT_ONCE_MS && (at === 'Stop' ? !answer.block : ran === 0));
  }
  await later(STOP_AFTER_MS);
  ok(`${name}: and starts no program and blames no service`, runs.length === 0 && log.length === 0);
}

async function whenThePersonStops() {
  let asked = 0;
  const silent = await standIn((request, _, reply) => { if (request.url === '/health') reply({ pid: 1 }); else asked += 1; });
  await stoppedIn('a check that goes on', machine(silent.lease), () => asked > 0);
  silent.close();

  const starting = machine();
  writeFileSync(join(starting.place, 'start.claim'), '');
  await stoppedIn('a service that is starting', starting, () => true);

  const gone = new AbortController();
  gone.abort();
  const { $, runs } = session({ env: starting.env, id: 'events', cwd });
  ok('a call stopped before it is sent is not sent', (await callTool($, bash(), { signal: gone.signal })).ran === 0 && runs.length === 0);
}

try {
  await theAnswerOfEachEvent();
  await theAnswerToACall();
  await whoseCallItIs();
  await withoutAnAnswer();
  await whenThePersonStops();
} finally {
  cleanup();
}
done();
