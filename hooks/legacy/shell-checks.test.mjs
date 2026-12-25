// shell-checks (KIT-T2257): the shared process of the shell checks. A check that hangs, crashes or dies costs only itself, several
// answers become one, and the launcher line does what the lines of the single checks did. Stub checks in a copy of the hooks.
// Run: node hooks/shell-checks.test.mjs

import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInLanes } from './lib/shared-run/lanes.mjs';
import { mergeResults } from './lib/shared-run/merge.mjs';
import { APART_ENV, APART_FILE, SHELL_CHECKS, SHELL_GROUP, wiredHooks } from '../lib/shared-run/shell-checks-list.mjs';
import { ENV, ROOT, cleanup, project, reporter, tmpDir, hookFile } from '../test-harness.mjs';

const { ok, done } = reporter('shell-checks');
const REFUSED = 2;
const LIMIT_MS = 2500;
const STALL_MS = 400;
const FAR_MS = 60000;
const HANG = 'for (;;) {}\n';

const dir = tmpDir('kit-lanes-');
const stub = (name, source) => {
  const file = join(dir, `${name}.mjs`);
  writeFileSync(file, source);
  return { file, limitMs: LIMIT_MS };
};
const run = (checks, options = {}) => runInLanes(checks, { input: '{"n":7}', laneFile: hookFile(SHELL_GROUP), endBy: Date.now() + FAR_MS, stallMs: STALL_MS, ...options });
const said = (text) => stub(text, `console.log(${JSON.stringify(text)});\n`);

async function lanes() {
  const plain = await run([
    said('one'),
    stub('refuses', "process.stderr.write('BLOCKED: no\\n'); process.exit(2); console.log('after');\n"),
    stub('reads', "let raw = ''; for await (const chunk of process.stdin) raw += chunk; console.log(JSON.parse(raw).n);\n"),
    stub('throws', "throw new Error('broken check');\n"),
    stub('late', "setTimeout(() => console.log('too late'), 50); process.exit(0);\n"),
    stub('in-try', "try { process.stderr.write('no\\n'); process.exit(2); } catch (e) { const { checkFault } = await import(" + JSON.stringify(new URL('../lib/check-fault.mjs', import.meta.url).href) + "); checkFault('g', 'c', e); console.log('went on'); }\n"),
    stub('listens', "process.on('exit', () => process.stderr.write('last words\\n')); process.exit(0);\n"),
    stub('waits', "await new Promise((r) => setTimeout(r, 120)); console.log('waited');\n"),
    stub('unawaited', "async function main() { await new Promise((r) => setTimeout(r, 60)); console.log('main'); }\nmain();\n"),
    stub('unsettled', 'await new Promise(() => {});\n'),
  ]);
  const [one, refuses, reads, throws, late, inTry, listens, waits, unawaited, unsettled] = plain;
  ok('a check whose work outlives its loading is waited for', unawaited.status === 0 && unawaited.stdout === 'main\n', JSON.stringify(unawaited));
  ok('a check that waits for nothing ends as node ends it', unsettled.status === 13, JSON.stringify(unsettled));
  ok('each check has its own output and status', one.status === 0 && one.stdout === 'one\n' && refuses.status === REFUSED && refuses.stderr === 'BLOCKED: no\n' && !refuses.stdout);
  ok('every check reads the whole payload', reads.stdout === '7\n');
  ok('a check that throws ends with status 1 and its stack', throws.status === 1 && /broken check/.test(throws.stderr));
  ok('what a check does after its exit reaches no other check', !plain.some((r) => /too late/.test(r.stdout)) && late.status === 0);
  ok('an exit inside a check\'s own try ends the check and is no fault', inTry.status === REFUSED && !inTry.stdout && inTry.stderr === 'no\n', JSON.stringify(inTry));
  ok('a check\'s exit listener speaks before its output closes', listens.stderr === 'last words\n' && !waits.stderr);
  ok('a check that waits is waited for', waits.stdout === 'waited\n');

  const started = Date.now();
  const stalled = await run([said('a'), stub('hang-1', HANG), said('b'), stub('hang-2', HANG), stub('hang-3', HANG), stub('hang-4', HANG), stub('hang-5', HANG), said('c')]);
  const took = Date.now() - started;
  ok('checks around stalled ones still answer', [0, 2, 7].every((i) => stalled[i].status === 0 && stalled[i].stdout));
  ok('a stalled check ends at its own limit', [1, 3, 4, 5, 6].every((i) => stalled[i].error?.code === 'ETIMEDOUT' && stalled[i].ms >= LIMIT_MS));
  ok('stalls do not add up', took < 5 * LIMIT_MS, `${took} ms`);

  const died = await run([stub('dies', "process.kill(process.pid, 'SIGKILL');\n"), said('d')]);
  ok('a check that kills its process is charged alone', died[0].status !== 0 && !died[0].error && died[1].stdout === 'd\n', JSON.stringify(died));
  const unstarted = await run([said('e'), said('f')], { laneFile: join(dir, 'absent.mjs') });
  ok('checks of a process that does not start are handed back', unstarted.every((r) => r.unstarted));
  const outOfTime = await run([{ ...stub('hang-6', HANG), limitMs: FAR_MS }], { endBy: Date.now() + 2 * LIMIT_MS });
  ok('no check outlives the end of the call\'s checks', outOfTime[0].error?.code === 'ETIMEDOUT' && outOfTime[0].ms <= 2 * LIMIT_MS + STALL_MS, JSON.stringify(outOfTime));
}

const context = (additionalContext, extra = {}) => JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext }, ...extra });
const update = (updatedInput) => JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', updatedInput } });
const row = (fields) => ({ script: 'x.mjs', status: 0, stdout: '', stderr: '', ...fields });

function merging() {
  const refused = mergeResults([row({ stdout: context('note') }), row({ status: REFUSED, stderr: 'first' }), row({ status: REFUSED, stderr: 'second\n' }), row({ stderr: 'aside\n' })]);
  ok('every refusal is said in order, then the notes', refused.status === REFUSED && refused.stderr === 'first\nsecond\nnote', JSON.stringify(refused));
  ok('what the model never saw of a passing check stays off the refusal', refused.stdout === 'aside\n');
  const input = { command: 'a', description: 'b', timeout: 5 };
  const changed = JSON.parse(mergeResults([row({ stdout: update({ ...input, command: 'wrapped a' }) }), row({ stdout: update({ ...input, description: '[tag] b' }) })], input).stdout);
  ok('two checks that change the call both take effect', JSON.stringify(changed.hookSpecificOutput.updatedInput) === JSON.stringify({ command: 'wrapped a', description: '[tag] b', timeout: 5 }));
  const both = JSON.parse(mergeResults([row({ stdout: context('one', { systemMessage: 'm1' }) }), row({ stdout: context('two', { systemMessage: 'm2' }) })]).stdout);
  ok('notes and messages are joined in order', both.hookSpecificOutput.additionalContext === 'one\ntwo' && both.systemMessage === 'm1\nm2');
  ok('one answer passes unchanged', mergeResults([row({ stdout: context('one') }), row({})]).stdout === context('one'));
  const crashed = mergeResults([row({ status: 1, stderr: 'stack\n' }), row({ stdout: context('kept') })]);
  ok('a crash beside an answer loses neither', crashed.status === 0 && crashed.stdout === context('kept') && crashed.stderr === 'stack\n');
  ok('a crash with no answer keeps its status', mergeResults([row({ status: 1, stderr: 'stack\n' }), row({})]).status === 1);
  ok('a refusal beats a crash', mergeResults([row({ status: 1 }), row({ status: REFUSED, stderr: 'no' })]).status === REFUSED);
}

// A copy of the hooks in which every check is a stub that passes, so a case decides what single checks do.
function stubbedLauncher() {
  const kit = tmpDir('kit-shell-checks-');
  const own = (src) => !/\.test\.mjs$/.test(src);
  for (const part of ['hooks', 'scripts']) cpSync(join(ROOT, part), join(kit, part), { recursive: true, filter: own });
  const store = project('required');
  const home = join(kit, 'home');
  mkdirSync(home);
  const checks = [...new Set(Object.values(SHELL_CHECKS).flat())];
  const reset = (sources = {}) => { for (const name of checks) writeFileSync(join(kit, 'hooks', 'legacy', name), sources[name] || 'process.exit(0);\n'); };
  const call = (payload, env = {}) => {
    const r = spawnSync(process.execPath, [join(kit, 'hooks', 'legacy', 'compat-run.mjs'), SHELL_GROUP], {
      cwd: store, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'node edit.mjs' }, cwd: store, ...payload }),
      env: { ...ENV, CLAUDE_HOME: home, CLAUDE_KIT_BUG_STORE: store, CLAUDE_KIT_TURN_STATE: join(kit, 'state'), [APART_ENV]: '', ...env },
    });
    return { status: r.status, stdout: r.stdout, stderr: r.stderr };
  };
  return { reset, call, home, tickets: () => readdirSync(join(store, '.ai', 'tickets')).map((f) => readFileSync(join(store, '.ai', 'tickets', f), 'utf8')) };
}

function launching() {
  const { reset, call, home, tickets } = stubbedLauncher();
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  const apart = { [APART_ENV]: 'apart' };
  const refusing = {
    'branch-guard.mjs': "process.stderr.write('BLOCKED: a branch (check-id branch-x)\\n'); process.exit(2);\n",
    'query-gate.mjs': `console.log(${JSON.stringify(context('a note'))});\n`,
    'build-wrap.mjs': "process.stderr.write('BLOCKED: a build\\n'); process.exit(2);\n",
  };
  reset(refusing);
  const shared = call({});
  ok('the line refuses with every refusal, then the notes', shared.status === REFUSED && shared.stderr === 'BLOCKED: a branch (check-id branch-x)\nBLOCKED: a build\na note', JSON.stringify(shared));
  ok('switched back by the variable, the answer is the same', same(shared, call({}, apart)));
  reset({ 'progress.mjs': "console.log(process.ppid);\n", 'row-tag.mjs': 'console.log(process.ppid);\n' });
  const parents = (r) => new Set(r.stdout.trim().split('\n')).size;
  ok('the checks share one process, and one each once the switch file is there', parents(call({})) === 1 && (() => {
    writeFileSync(join(home, APART_FILE), '');
    const split = parents(call({}));
    writeFileSync(join(home, APART_FILE), '');
    return split === 2;
  })());
  ok('the variable overrides the switch file', parents(call({}, { [APART_ENV]: 'together' })) === 1);

  const together = { [APART_ENV]: 'together' };
  const LIMIT = { ...together, CLAUDE_KIT_HOOK_LIMIT_MS: '3000' };
  reset({ 'query-gate.mjs': HANG, 'branch-guard.mjs': refusing['branch-guard.mjs'] });
  const hung = call({}, LIMIT);
  ok('a check that hangs fails open and hides no refusal', hung.status === REFUSED && /a branch/.test(hung.stderr), JSON.stringify(hung));
  reset({ 'query-gate.mjs': HANG });
  const open = call({}, LIMIT);
  ok('a check ended at its limit is reported as its own line reported it', open.status === 0 && /compat-run: query-gate\.mjs passed its 3000 ms limit and was ended; failing open \(launcher cpu \d+ ms; boot \d+, payload \d+, hook \d+, after \d+ ms\)/.test(open.stderr), JSON.stringify(open));
  reset({ 'hand-write-detect.mjs': HANG });
  ok('the check that fails closed still refuses at its limit', call({}, LIMIT).status === REFUSED);

  reset({ 'license-guard.mjs': "throw new Error('license broke');\n" });
  const crash = call({}, together);
  ok('a crash keeps its status and is filed as that check\'s ticket', crash.status === 1 && /license broke/.test(crash.stderr) && tickets().some((t) => t.includes('license-guard.mjs crashed')), JSON.stringify(crash));

  reset({ 'broken-crate-notice.mjs': "console.log('every tool');\n", 'crate-check.mjs': "console.log('shell only');\n" });
  const other = call({ hook_event_name: 'PostToolUse', tool_name: 'Read', tool_input: {} }, together);
  ok('a tool that is no shell meets only the check of every tool', other.status === 0 && /every tool/.test(other.stdout) && !/shell only/.test(other.stdout), JSON.stringify(other));
  ok('an event with no check passes in silence', same(call({ hook_event_name: 'Stop', tool_name: undefined }, together), { status: 0, stdout: '', stderr: '' }));
}

try {
  await lanes();
  merging();
  launching();
  const wired = wiredHooks(hookFile('hooks.json'));
  ok('hooks.json runs every shell check exactly once per event for Bash and PowerShell', Object.entries(SHELL_CHECKS).every(([event, scripts]) => scripts.every((script) => ['Bash', 'PowerShell'].every((tool) => (
    wired.filter((w) => w.event === event && w.script === script && (!w.matcher || w.matcher.split('|').includes(tool))).length === 1)))));
} finally {
  cleanup();
}
done();
