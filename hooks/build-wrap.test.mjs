// build-wrap.test.mjs — every shell command that runs a Rust build tool gets the build-budget shims ahead on PATH (KIT-D135).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { shimmedCommand } from './lib/build-wrap.mjs';
import { buildWaitCommand } from './lib/build-write-hold.mjs';

const HOOK = new URL('./legacy/build-wrap.mjs', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
const ROW_TAG = new URL('./legacy/row-tag.mjs', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
const SHIMS = 'build-shims';

const hook = (script, tool_name, tool_input) => {
  const r = spawnSync(process.execPath, [script], { input: JSON.stringify({ tool_name, tool_input }), encoding: 'utf8' });
  return { code: r.status, out: r.stdout ? JSON.parse(r.stdout).hookSpecificOutput.updatedInput : null };
};
const call = (tool_input, ids = {}, tool_name = 'Bash') => spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name, tool_input, ...ids }), encoding: 'utf8' });
const resendOf = (r) => r.stderr.split('\n').find((l) => /^(export |\$env:)/.test(l));

test('a command that runs cargo, nextest or ndk is led by the shim directory', () => {
  for (const cmd of ['cargo test -p x', 'cd rust && cargo t | tail -5', 'FOO=1 cargo-nextest run', 'cargo-ndk -t arm64-v8a build', 'bash -c "cargo build"']) {
    assert.ok(shimmedCommand(cmd, 'Bash')?.includes(SHIMS), cmd);
    assert.ok(shimmedCommand(cmd, 'Bash').endsWith(cmd), `${cmd} is kept whole`);
  }
});

test('PowerShell gets the same prefix in its own syntax', () => {
  assert.match(shimmedCommand('cargo build', 'PowerShell'), /^\$env:PATH = '.*build-shims;' \+ \$env:PATH; cargo build$/);
});

test('a writer is exported to the build, in each shell\'s syntax, and absent when none is known (KIT-T1114)', () => {
  assert.match(shimmedCommand('cargo test', 'Bash', undefined, 'S1|agent-7'), /^export CLAUDE_KIT_BUILD_WRITER='S1\|agent-7'; export PATH=.*build-shims.*; cargo test$/);
  assert.match(shimmedCommand('cargo test', 'PowerShell', undefined, 'S1|'), /^\$env:CLAUDE_KIT_BUILD_WRITER = 'S1\|'; \$env:PATH = /);
  assert.ok(!shimmedCommand('cargo test', 'Bash', undefined, '').includes('CLAUDE_KIT_BUILD_WRITER'));
  assert.ok(!shimmedCommand('cargo test', 'Bash', undefined, "x'; rm -rf /; '").includes("rm -rf /;"), 'a writer id cannot break out of its quotes');
});

test('a builds --run is run with the writer, so its run record and the build hold name the agent (KIT-T1320)', () => {
  const run = 'builds --run "cargo test -p rg-graphics --test sky_volume" --out target/sky.txt';
  assert.equal(shimmedCommand(run, 'Bash', undefined, 'S1|agent-7'), `export CLAUDE_KIT_BUILD_WRITER='S1|agent-7'; ${run}`);
  assert.equal(shimmedCommand(run, 'PowerShell', undefined, 'S1|agent-7'), `$env:CLAUDE_KIT_BUILD_WRITER = 'S1|agent-7'; ${run}`);
  assert.equal(shimmedCommand(run, 'Bash'), null, 'no writer known: left alone');
  assert.equal(shimmedCommand('builds --result run-1', 'Bash', undefined, 'S1|agent-7'), null, 'reading a result needs no writer');
});

test('commands that build nothing, and broker calls that name cargo in a test, are left alone', () => {
  for (const cmd of ['ls -la', 'git status', 'q code "cargo test"', 'node scripts/broker/submit.mjs --test "cargo t -p x"', 'node scripts/broker/wait.mjs abc']) {
    assert.equal(shimmedCommand(cmd, 'Bash'), null, cmd);
  }
  assert.equal(shimmedCommand(shimmedCommand('cargo check', 'Bash'), 'Bash'), null, 'never wrapped twice');
});

const AGENT = { session_id: 'S9', agent_id: 'agent-3' };

test('KIT-T1924: a foreground cargo command is blocked once with the exact command to resend, and the hook rewrites nothing', () => {
  const blocked = call({ command: 'cargo test -p x', timeout: 5000 }, AGENT);
  assert.equal(blocked.status, 2);
  assert.equal(blocked.stdout, '', 'no updatedInput is emitted');
  const resend = resendOf(blocked);
  assert.match(resend, /^export CLAUDE_KIT_BUILD_WRITER='S9\|agent-3'; export PATH=".*build-shims.*"; cargo test -p x$/);
  assert.match(blocked.stderr, /build-wrap/);
  assert.equal(call({ command: resend }, AGENT).status, 0, 'the resend passes untouched');
  assert.equal(call({ command: resend }, AGENT).stdout, '');
});

test('KIT-T1924: a builds --run or --wait without the writer is blocked with the prefixed command; with it, it passes', () => {
  const run = 'builds --run "cargo check -p x" --out target/x.txt --timeout 170 --tool-timeout 180';
  const blocked = call({ command: run }, AGENT);
  assert.equal(blocked.status, 2);
  assert.equal(resendOf(blocked), `export CLAUDE_KIT_BUILD_WRITER='S9|agent-3'; ${run}`);
  assert.equal(call({ command: resendOf(blocked) }, AGENT).status, 0);
  assert.equal(call({ command: 'builds --wait x' }, AGENT).status, 2);
  assert.equal(call({ command: 'builds --result run-1' }, AGENT).status, 0, 'reading a result needs no writer');
});

test('KIT-T1924: PowerShell is told the resend in its own syntax', () => {
  const blocked = call({ command: 'cargo build' }, AGENT, 'PowerShell');
  assert.equal(blocked.status, 2);
  assert.match(resendOf(blocked), /^\$env:CLAUDE_KIT_BUILD_WRITER = 'S9\|agent-3'; \$env:PATH = '.*build-shims;' \+ \$env:PATH; cargo build$/);
});

test('KIT-T1924: a non-cargo command, a background command and a payload with no session are untouched or named without a writer', () => {
  for (const command of ['ls -la', 'git status', 'q code "cargo test"', 'node scripts/broker/wait.mjs abc']) {
    const r = call({ command }, AGENT);
    assert.deepEqual([r.status, r.stdout, r.stderr], [0, '', ''], command);
  }
  assert.equal(call({ command: 'cargo build', run_in_background: true }, AGENT).status, 0);
  const noSession = call({ command: 'cargo test' });
  assert.equal(noSession.status, 2);
  assert.ok(!resendOf(noSession).includes('CLAUDE_KIT_BUILD_WRITER'), 'a payload with no session names no writer');
});

test('KIT-T1995: a blocked build chained with a git read resends the build alone and names the git command as its own call', () => {
  const blocked = call({ command: 'cargo check --tests; git diff --stat' }, AGENT);
  assert.equal(blocked.status, 2);
  const resend = resendOf(blocked);
  assert.match(resend, /^export CLAUDE_KIT_BUILD_WRITER='S9\|agent-3'; export PATH=".*build-shims.*"; cargo check --tests$/);
  assert.ok(!/git/.test(resend.replace(/build-shims/g, '')), 'the printed resend holds no git command');
  assert.match(blocked.stderr, /Call 2, the git command by itself, with no prefix:\n\ngit diff --stat\n/);
  assert.match(blocked.stderr, /Send two calls/);
  assert.ok(!blocked.stderr.includes('Resend the call with this prefix'), 'the whole-call wording is gone');
  assert.equal(call({ command: resend }, AGENT).status, 0, 'the build-only resend passes');
  const chain = resendOf(call({ command: 'cd x && cargo test 2>&1 | tail -5 && git log -1' }, AGENT));
  assert.match(chain, /; cd x && cargo test 2>&1 \| tail -5$/);
  const inside = call({ command: 'bash -c "cargo check; git status"' }, AGENT);
  assert.equal(inside.status, 2);
  assert.ok(!resendOf(inside), 'a build and a git call in one word cannot be separated: no resend is printed');
  assert.match(inside.stderr, /Send two calls/);
});

test('KIT-T1995: a blocked build with no git command keeps the whole-call resend text', () => {
  const blocked = call({ command: 'cargo check --tests; ls target' }, AGENT);
  assert.equal(blocked.status, 2);
  assert.match(blocked.stderr, /Resend the call with this prefix already in place/);
  assert.match(resendOf(blocked), /; cargo check --tests; ls target$/);
  assert.ok(!blocked.stderr.includes('Send two calls'));
});

test('KIT-T2095: a builds --run of a git push is blocked once with the whole-call resend, and the resend passes build-wrap', () => {
  const push = 'builds --run "git push origin HEAD:main" --out target/push.txt --timeout 170 --tool-timeout 180';
  const blocked = call({ command: push }, AGENT);
  assert.equal(blocked.status, 2);
  assert.equal(resendOf(blocked), `export CLAUDE_KIT_BUILD_WRITER='S9|agent-3'; ${push}`);
  assert.ok(!blocked.stderr.includes('Send two calls'), 'the git inside the quoted command needs no second call');
  assert.match(blocked.stderr, /Resend the call with this prefix already in place/);
  assert.equal(call({ command: resendOf(blocked) }, AGENT).status, 0, 'the resend passes untouched');
  const chained = resendOf(call({ command: 'builds --run "cargo check" --out target/c.txt; git log -1' }, AGENT));
  assert.equal(chained, `export CLAUDE_KIT_BUILD_WRITER='S9|agent-3'; builds --run "cargo check" --out target/c.txt; git log -1`);
});

test('KIT-T1930: the wait command the build-write hold prints is accepted by the build-wrap gate verbatim', () => {
  const printed = buildWaitCommand('D:/dev/x/crates/a/src/one.rs', 'S9|agent-3');
  assert.match(printed, /^export CLAUDE_KIT_BUILD_WRITER='S9\|agent-3'; builds --wait "/);
  const verdict = call({ command: printed }, AGENT);
  assert.deepEqual([verdict.status, verdict.stdout, verdict.stderr], [0, '', ''], 'the printed wait passes untouched');
  assert.equal(call({ command: printed.replace(/^[^;]*; /, '') }, AGENT).status, 2, 'control: without the prefix the same wait is blocked');
  assert.ok(!buildWaitCommand('D:/dev/x/a.rs').includes('CLAUDE_KIT_BUILD_WRITER'), 'no writer known: no prefix');
});

test('KIT-T1932: a search whose quoted text names a builds --wait or --run is no build call; a real one is', () => {
  for (const command of ['q code "builds --wait" --path hooks', 'q code "buildWaitCommand|builds --wait" --regex', 'q fts "builds --run" --any', 'echo "x; builds --wait y"', 'git log --grep="builds --run"']) {
    assert.deepEqual([call({ command }, AGENT).status, call({ command }, AGENT).stderr], [0, ''], command);
  }
  for (const command of ['builds --wait x', 'cd d && builds --run "cargo check" --out o.txt', 'FOO=1 builds.cmd --wait x', 'bash -c "builds --wait x"']) {
    assert.equal(call({ command }, AGENT).status, 2, command);
  }
});

test('a background cargo command is wrapped by row-tag in the same input as its description, never by the hook alone', () => {
  assert.equal(hook(HOOK, 'Bash', { command: 'cargo build', run_in_background: true }).out, null);
  const r = hook(ROW_TAG, 'Bash', { command: 'cargo build', description: 'Build', run_in_background: true });
  assert.ok(r.out.command.includes(SHIMS));
  assert.match(r.out.description, /Build/);
});
