// land-patch and the write gates (KIT-T2069): the PreToolUse shell gate lets the verb through where it refuses the same landing as
// a raw `git apply`; the hand-write check blames the call for no file the verb wrote; the writer that ran it owns the landed files,
// so its stop is told to check their crate. Run: node hooks/land-patch-gates.test.mjs

import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

import { cleanup, ENV, git, hook, reporter, TMP_REG, tmpDir, hookFile } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';
import { runVerb, scenario } from '../land-patch-fixture.mjs';

const { ok, done } = reporter('land-patch-gates');
const harness = handWriteHarness();
process.env.CLAUDE_KIT_REGISTRY = TMP_REG;
process.env.CLAUDE_KIT_TURN_STATE = harness.state;

const shellGate = (d, command) => hook('source-shell-gate.mjs', { session_id: 'S1', tool_name: 'Bash', tool_input: { command } }, d);
const crateHook = (d, payload) => spawnSync(process.execPath, [hookFile('crate-check.mjs')], {
  cwd: d, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_TURN_STATE: harness.state, CLAUDE_KIT_HOLDERS_DIR: tmpDir('land-holders-') }, input: JSON.stringify({ session_id: 'S1', cwd: d, ...payload }),
});

try {
  const s = scenario();
  const land = `land-patch ${s.patch.replace(/\\/g, '/')} --include 'src/*'`;
  const verbCall = shellGate(s.d, land);
  ok('the shell gate lets a land-patch call through', verbCall.code === 0);
  const raw = shellGate(s.d, `git apply --3way --include=src/a.mjs ${s.patch.replace(/\\/g, '/')}`);
  ok('negative control: the same landing as a raw git apply is still refused', raw.code === 2 && /source-shell-write/.test(raw.out));

  const viaVerb = harness.call(s.d, 'S1', land, () => runVerb(s.d, [s.patch, '--include', 'src/*']));
  ok('the files the verb wrote are no hand write', viaVerb.status === 0 && !viaVerb.stderr.includes('HAND WRITE'));

  // No spelling of the command decides whether the call is checked: every land-patch call takes the tree snapshot, and only the
  // exact bytes the verb recorded are exempt.
  const writeZ = (d) => spawnSync(process.execPath, ['--input-type=commonjs', '-e', "require('fs').writeFileSync('src/z.mjs', 'export const z = 9;\\n')"], { cwd: d });
  const spellings = [
    ['the bare verb', (p) => `land-patch ${p} --include 'docs/*'`],
    ['behind an environment assignment', (p) => `PATH=/tmp/x:$PATH land-patch ${p} --include 'docs/*'`],
    ['behind a runtime override', (p) => `CLAUDE_KIT_RUNTIME=/tmp/x land-patch ${p} --include 'docs/*'`],
    ['behind NODE_OPTIONS', (p) => `NODE_OPTIONS=--require=/tmp/x.js land-patch ${p} --include 'docs/*'`],
    ['beside a cd', (p) => `cd . && land-patch ${p} --include 'docs/*'`],
  ];
  for (const [name, spell] of spellings) {
    const t = scenario();
    const flagged = harness.call(t.d, 'S1', spell(t.patch.replace(/\\/g, '/')), () => {
      runVerb(t.d, [t.patch, '--include', 'docs/*']);
      writeZ(t.d);
    });
    ok(`a source file written in a call with the verb ${name} is a hand write, the verb's own file is not`, flagged.status === 2 && flagged.stderr.includes('src/z.mjs') && !flagged.stderr.includes('docs/c.md'));
  }

  const t2 = scenario();
  const rewritten = harness.call(t2.d, 'S1', `land-patch ${t2.patch.replace(/\\/g, '/')} --include 'src/a.mjs'`, () => {
    runVerb(t2.d, [t2.patch, '--include', 'src/a.mjs']);
    spawnSync(process.execPath, ['--input-type=commonjs', '-e', "require('fs').writeFileSync('src/a.mjs', 'export const a = 666;\\n')"], { cwd: t2.d });
  });
  ok('a file the verb wrote and the call then changed is no longer exempt: only the recorded bytes are', rewritten.status === 2 && rewritten.stderr.includes('src/a.mjs'));

  const crate = scenario({
    tracked: { 'crates/a/Cargo.toml': '[package]\nname = "a"\nversion = "0.1.0"\nedition = "2021"\n', 'crates/a/src/lib.rs': 'pub fn f() {}\n' },
    changed: { 'crates/a/src/lib.rs': 'pub fn f() { }\n' },
    untracked: {},
  });
  const command = `land-patch ${crate.patch.replace(/\\/g, '/')} --include 'crates/a/*'`;
  runVerb(crate.d, [crate.patch, '--include', 'crates/a/*']);
  const stop = (agent) => crateHook(crate.d, { hook_event_name: 'SubagentStop', agent_id: agent });
  ok('control: before the call is read for its agent, no writer owns the landed crate', stop('agentLander').status === 0);
  crateHook(crate.d, { hook_event_name: 'PostToolUse', tool_name: 'Bash', agent_id: 'agentLander', tool_input: { command }, tool_response: { stdout: 'land-patch: ok' } });
  const told = stop('agentLander');
  ok('the agent whose call ran the verb is told its landed crate has no cargo check', told.status === 2 && /crates\/a/.test(told.stderr) && /no cargo check after your last edit/.test(told.stderr));
  ok('another agent is not told', stop('agentOther').status === 0);
  const top = git(['rev-parse', '--show-toplevel'], crate.d).trim();
  crateHook(crate.d, { cwd: join(top, 'crates', 'a'), hook_event_name: 'PostToolUse', tool_name: 'Bash', agent_id: 'agentLander', tool_input: { command: 'cargo check -p a' }, tool_response: { stderr: '    Finished `dev` profile in 1s' } });
  ok('a passing cargo check of the crate then lets that agent stop', stop('agentLander').status === 0);

  const git2 = git(['status', '--porcelain'], crate.d);
  ok('the landed file is a change in the checkout (the landing is real)', /crates\/a\/src\/lib\.rs/.test(git2));
} finally {
  cleanup();
}
done();
