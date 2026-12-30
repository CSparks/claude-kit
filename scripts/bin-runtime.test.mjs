#!/usr/bin/env node
// The bare-name shims in bin/ that still name a script (q, t, cap, code-graph, builds, ...) run the published runtime's copy of it,
//never the checkout's, so a kit writer's half-finished edit never answers another session (KIT-T1633).
// Each shim pair is copied into a stub kit whose sibling script prints "live" beside a stub runtime whose copy
// prints "runtime"; both paths hold a space. Cases, through sh, cmd.exe and a bare name in PowerShell:
//   runtime published           -> the runtime copy runs, arguments intact, exit code forwarded
//   CLAUDE_KIT_LIVE=1           -> the checkout's copy runs
//   no runtime published        -> the checkout's copy runs
//   a published kit-q program   -> q runs it instead of the script (KIT-T2574)
//   words typed in PowerShell   -> q.ps1 hands them on unchanged (KIT-T2583)
//   CLAUDE_HOME / home default  -> the runtime is found without CLAUDE_KIT_RUNTIME
// Run: node scripts/bin-runtime.test.mjs

import { existsSync, mkdtempSync, mkdirSync, writeFileSync, copyFileSync, readFileSync, readdirSync, statSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname, delimiter, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import assert from 'node:assert/strict';

const KIT = join(dirname(fileURLToPath(import.meta.url)), '..');
const BIN = join(KIT, 'bin');
const IS_WIN = process.platform === 'win32';
const FAIL_EXIT = 3;

let pass = 0;
let fail = 0;
function test(name, fn) {
  try { fn(); pass++; console.log(`  ok    ${name}`); }
  catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const SH_SCRIPT = /^script=(\S+)$/m;
const CMD_SCRIPT = /^set "kit_script=([^"]+)"$/m;
const shims = readdirSync(BIN)
  .filter((name) => !extname(name) && statSync(join(BIN, name)).isFile())
  .map((name) => {
    const sh = readFileSync(join(BIN, name), 'utf8');
    const cmd = readFileSync(join(BIN, `${name}.cmd`), 'utf8');
    return { name, sh, cmd, script: (sh.match(SH_SCRIPT) || [])[1], cmdScript: (cmd.match(CMD_SCRIPT) || [])[1] };
  });

const tmpRoot = mkdtempSync(join(tmpdir(), 'kit-bin-runtime-'));
const kit = join(tmpRoot, 'kit dir');
const runtime = join(tmpRoot, 'run time');
const claudeHome = join(tmpRoot, 'claude home', '.claude');
const userHome = join(tmpRoot, 'user home');
const stub = (marker) => `console.log('${marker} argv=' + process.argv.slice(2).join('|'));\nif (process.argv.includes('fail')) process.exitCode = ${FAIL_EXIT};\n`;
const put = (file, text) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, text); };

for (const { name, script } of shims) {
  if (!script) continue;
  mkdirSync(join(kit, 'bin'), { recursive: true });
  copyFileSync(join(BIN, name), join(kit, 'bin', name));
  copyFileSync(join(BIN, `${name}.cmd`), join(kit, 'bin', `${name}.cmd`));
  if (existsSync(join(BIN, `${name}.ps1`))) copyFileSync(join(BIN, `${name}.ps1`), join(kit, 'bin', `${name}.ps1`));
  put(join(kit, script), stub('live'));
  for (const root of [runtime, join(claudeHome, 'claude-kit-runtime'), join(userHome, '.claude', 'claude-kit-runtime')]) put(join(root, 'current', script), stub('runtime'));
}

// Node stands in for the published program: it runs the script its first argument names.
const programRuntime = join(tmpRoot, 'program run time');
const programStub = join(tmpRoot, 'program stub.js');
put(join(programRuntime, 'current', 'scripts', 'q.mjs'), stub('runtime'));
put(programStub, stub('program'));
mkdirSync(join(programRuntime, 'current', 'bin'), { recursive: true });
copyFileSync(process.execPath, join(programRuntime, 'current', 'bin', IS_WIN ? 'kit-q.exe' : 'kit-q'));

// ISOLATION: a launch that ever reaches a real kit script finds no project store to write to.
const baseEnv = { ...process.env, CLAUDE_KIT_REGISTRY: join(tmpRoot, 'registry.json'), CLAUDE_PLUGIN_ROOT: join(tmpRoot, 'plugin') };
for (const key of ['CLAUDE_KIT_LIVE', 'CLAUDE_KIT_RUNTIME', 'CLAUDE_HOME']) delete baseEnv[key];
writeFileSync(baseEnv.CLAUDE_KIT_REGISTRY, '{}');
const withEnv = (extra) => ({ ...baseEnv, ...extra });
const staged = new Set(shims.filter((s) => s.script).map((s) => s.name));

const quoteAll = (args) => args.map((a) => `"${a}"`).join(' ');
const viaSh = (name, args, env) => spawnSync('sh', ['-c', `"${join(kit, 'bin', name).replaceAll('\\', '/')}" ${quoteAll(args)}`], { env, encoding: 'utf8' });
const viaCmd = (name, args, env) => spawnSync('cmd.exe', ['/d', '/s', '/c', `""${join(kit, 'bin', `${name}.cmd`)}" ${quoteAll(args)}"`],
  { env, encoding: 'utf8', windowsVerbatimArguments: true });
const psQuote = (a) => `'${a.replaceAll("'", "''")}'`;
const viaPowerShell = (name, args, env) => spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', `& ${name} ${args.map(psQuote).join(' ')}; exit $LASTEXITCODE`],
  { env: { ...env, PATH: `${join(kit, 'bin')}${delimiter}${env.PATH || env.Path || ''}` }, encoding: 'utf8' });

// A name the stub kit lacks is never launched: PowerShell would resolve it to the real kit on PATH.
const guarded = (launch) => (name, args, env) => {
  assert.ok(staged.has(name), `${name} is not a runtime-resolving shim, so it is not launched`);
  return launch(name, args, env);
};
const LAUNCHERS = [];
if (spawnSync('sh', ['-c', 'exit 0']).status === 0) LAUNCHERS.push({ label: 'sh', launch: guarded(viaSh) });
if (IS_WIN) LAUNCHERS.push({ label: 'cmd.exe', launch: guarded(viaCmd) }, { label: 'PowerShell bare name', launch: guarded(viaPowerShell) });

test('at least one launcher is runnable here', () => assert.ok(LAUNCHERS.length > 0));
test('every shim in bin/ has a .cmd twin naming the same script, or the same command of the kit program', () => {
  assert.ok(shims.length > 0, 'no shims found');
  for (const { name, sh, cmd, script, cmdScript } of shims) {
    if (!script) {
      // How these start: rust/crates/kit-api/tests/launchers.rs.
      assert.ok(sh.includes(`exec "$program" ${name} "$@"`) && cmd.includes(`"%kit_program%" ${name} %*`) && !cmdScript, `${name}: neither a "script=<path>" line nor its command of the kit program`);
      continue;
    }
    assert.equal(cmdScript && cmdScript.replaceAll('\\', '/'), script, `${name}.cmd names another script`);
  }
});

const expectRun = (r, marker, args) => {
  assert.equal(r.status, 0, `exit ${r.status}; stderr: ${(r.stderr || '').trim()}`);
  assert.match(r.stdout, new RegExp(`^${marker} argv=${args.join('\\|')}$`, 'm'), r.stdout);
};

for (const { label, launch } of LAUNCHERS) {
  for (const { name, script } of shims) {
    if (!script) continue;
    test(`${label}: ${name} runs the published runtime's ${script}`, () => {
      expectRun(launch(name, ['two words'], withEnv({ CLAUDE_KIT_RUNTIME: runtime })), 'runtime', ['two words']);
    });
    test(`${label}: ${name} with CLAUDE_KIT_LIVE=1 runs the checkout's ${script}`, () => {
      expectRun(launch(name, ['x'], withEnv({ CLAUDE_KIT_RUNTIME: runtime, CLAUDE_KIT_LIVE: '1' })), 'live', ['x']);
    });
  }

  test(`${label}: q forwards the runtime script's exit code`, () => {
    const r = launch('q', ['fail'], withEnv({ CLAUDE_KIT_RUNTIME: runtime }));
    assert.equal(r.status, FAIL_EXIT, `exit ${r.status}; stdout: ${r.stdout}`);
    assert.match(r.stdout, /^runtime argv=fail$/m, r.stdout);
  });
  test(`${label}: q runs the program the published runtime holds, its arguments and exit code intact`, () => {
    const r = launch('q', [programStub, 'two words', '(a) | b', 'fail'], withEnv({ CLAUDE_KIT_RUNTIME: programRuntime }));
    assert.equal(r.status, FAIL_EXIT, `exit ${r.status}; stderr: ${r.stderr}`);
    assert.match(r.stdout, /^program argv=two words\|\(a\) \| b\|fail$/m, r.stdout);
  });
  test(`${label}: q with CLAUDE_KIT_LIVE=1 runs the checkout's script beside a published program`, () => {
    expectRun(launch('q', ['x'], withEnv({ CLAUDE_KIT_RUNTIME: programRuntime, CLAUDE_KIT_LIVE: '1' })), 'live', ['x']);
  });
  test(`${label}: q with no published runtime runs the checkout's script`, () => {
    expectRun(launch('q', ['x'], withEnv({ CLAUDE_KIT_RUNTIME: join(tmpRoot, 'no runtime') })), 'live', ['x']);
  });
  test(`${label}: q finds the runtime under CLAUDE_HOME`, () => {
    expectRun(launch('q', ['x'], withEnv({ CLAUDE_HOME: claudeHome })), 'runtime', ['x']);
  });
  test(`${label}: q finds the runtime under the user's home`, () => {
    expectRun(launch('q', ['x'], withEnv({ HOME: userHome, USERPROFILE: userHome })), 'runtime', ['x']);
  });
}

// What an agent types at a PowerShell prompt, and the words the program has to get.
const TYPED = [
  ["code '(a)|b' --limit 3", ['code', '(a)|b', '--limit', '3']],
  ["code 'x&y' --type fn,struct 1.0", ['code', 'x&y', '--type', 'fn,struct', '1.0']],
  ["code -- --capture -C 2", ['code', '--', '--capture', '-C', '2']],
  ["code 'say \"hi\" x' 'a \\' ''", ['code', 'say "hi" x', 'a \\', '']],
  ["code '^a%PATH%$'", ['code', '^a%PATH%$']],
];
if (IS_WIN) {
  put(join(tmpRoot, 'words.js'), 'console.log(JSON.stringify(process.argv.slice(2)))');
  for (const [typed, words] of TYPED) {
    test(`PowerShell: q ${typed} reaches the program word for word (KIT-T2583)`, () => {
      const env = withEnv({ CLAUDE_KIT_RUNTIME: programRuntime });
      const r = spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', '-'], {
        input: `q '${join(tmpRoot, 'words.js')}' ${typed}\n`, encoding: 'utf8',
        env: { ...env, PATH: `${join(kit, 'bin')}${delimiter}${env.PATH || env.Path || ''}` },
      });
      assert.deepEqual(JSON.parse(r.stdout || 'null'), words, r.stderr);
    });
  }
}

rmSync(tmpRoot, { recursive: true, force: true });
console.log(`\nbin-runtime: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
