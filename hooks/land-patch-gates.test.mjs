// land-patch and the write gates (KIT-T2069): the PreToolUse shell gate lets the verb through where it refuses the same landing as
// a raw `git apply`; the hand-write check blames the call for no file the verb wrote; the writer that ran it owns the landed files,
// so its stop is told to check their crate. Run: node hooks/land-patch-gates.test.mjs

import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

import { cleanup, ENV, git, HOOKS, hook, reporter, ROOT, TMP_REG, tmpDir } from './test-harness.mjs';
import { handWriteHarness } from './hand-write-harness.mjs';
import { isInertCommand } from './lib/inert-command.mjs';
import { landingOnly } from './lib/land-patch-call.mjs';
import { runVerb, scenario } from './land-patch-fixture.mjs';

const { ok, done } = reporter('land-patch-gates');
const harness = handWriteHarness();
process.env.CLAUDE_KIT_REGISTRY = TMP_REG;
process.env.CLAUDE_KIT_TURN_STATE = harness.state;

const shellGate = (d, command) => hook('source-shell-gate.mjs', { session_id: 'S1', tool_name: 'Bash', tool_input: { command } }, d);
const crateHook = (d, payload) => spawnSync(process.execPath, [join(HOOKS, 'crate-check.mjs')], {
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

  const s2 = scenario();
  const beside = harness.call(s2.d, 'S1', `land-patch ${s2.patch.replace(/\\/g, '/')} --include 'docs/*' && node -e "require('fs')"`, () => {
    runVerb(s2.d, [s2.patch, '--include', 'docs/*']);
    spawnSync(process.execPath, ['--input-type=commonjs', '-e', "require('fs').writeFileSync('src/z.mjs', 'export const z = 9;\\n')"], { cwd: s2.d });
  });
  ok('negative control: a source file written beside the verb in one call is still a hand write, the verb\'s own files are not', beside.status === 2 && beside.stderr.includes('src/z.mjs') && !beside.stderr.includes('docs/c.md'));

  const inert = (segment) => isInertCommand(segment, { root: s.d, shell: '' });
  const only = (command) => landingOnly(command, { shell: '', isInert: inert, cwd: s.d });
  const kitScript = join(ROOT, 'scripts', 'land-patch.mjs').replace(/\\/g, '/');
  ok('the verb alone, behind a cd, or beside readers and builds is a landing-only call', only(land) && only(`cd ${s.d.replace(/\\/g, '/')} && ${land}`) && only(`${land} && git status && cargo check -p a`));
  ok('node on the kit script is the verb too', only(`node ${kitScript} ${s.patch.replace(/\\/g, '/')} --include 'src/*'`));
  ok('negative control: a program at a path, a scratch script, or a redirect on the verb is no landing-only call', !only(`./land-patch p --include x`) && !only(`node ${join(tmpDir('land-scratch-'), 'land-patch.mjs').replace(/\\/g, '/')} p --include x`) && !only(`${land} > src/x.rs`) && !only(`${land} $(echo hi)`));
  ok('negative control: a segment that can write beside the verb makes it an ordinary call', !only(`${land} && node scratch.js`) && !only(`${land}; sed -i s/a/b/ src/a.mjs`));
  ok('no verb, no landing-only call', !only('git status') && !only('cargo check'));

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
