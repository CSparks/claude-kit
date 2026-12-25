// build-wrap-script.test.mjs — a build started from a script goes through the build shims (KIT-T2236). The cargo here is a
// stub that only reports what reached it: nothing is compiled.

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { shimmedCommand } from './lib/build-wrap.mjs';
import { resolveGitBash } from '../scripts/broker/git-bash.mjs';

const HOOK = fileURLToPath(new URL('./legacy/build-wrap.mjs', import.meta.url));
const WIN = process.platform === 'win32';
const root = mkdtempSync(join(tmpdir(), 'build-wrap-script-'));
after(() => rmSync(root, { recursive: true, force: true }));

const file = (name, text) => {
  const path = join(root, name);
  mkdirSync(join(path, '..'), { recursive: true });
  writeFileSync(path, text);
  return path;
};
file('build.sh', '#!/usr/bin/env bash\nset -e\nexport RUSTFLAGS=-g\ncargo build --release\n');
file('tools/outer.sh', 'echo starting\nbash inner.sh\n');
file('tools/inner.sh', 'if ! cargo check; then exit 1; fi\n');
file('run', '#!/bin/sh\nRUST_LOG=info cargo test\n');
file('b.ps1', 'Set-Location rust\ncargo build\n');
file('b.cmd', '@echo off\r\ncall cargo build\r\n');
file('shelled.mjs', "import { execSync } from 'node:child_process';\nexecSync('cargo build');\n");
file('spawned.mjs', "import { spawnSync } from 'node:child_process';\nspawnSync('cargo', ['build']);\n");
file('plain.sh', '# cargo build would go here\necho "run cargo build"\nls\n');
file('full.sh', '/c/Users/x/.cargo/bin/cargo.exe build\n');
file('package.json', JSON.stringify({ scripts: { native: 'cargo build -p app', viaScript: 'bash build.sh', lint: 'eslint .' } }));

const wrapped = (command, tool = 'Bash') => shimmedCommand(command, tool, undefined, '', root);

test('a script that builds is wrapped, however it is started', () => {
  for (const command of ['bash build.sh', 'sh ./build.sh --fast', './build.sh', 'source build.sh', '. ./build.sh', './run', 'FOO=1 bash build.sh | tail -5',
    'cd tools && bash outer.sh', 'bash tools/outer.sh', 'bash -c "bash build.sh"', `bash ${join(root, 'build.sh').replace(/\\/g, '/')}`,
    'npm run native', 'npm run viaScript', 'pnpm native', 'node shelled.mjs']) {
    assert.match(wrapped(command) ?? '', /build-shims/, command);
  }
});

test('a build typed behind a wrapper or a quoted assignment is wrapped', () => {
  for (const command of ['time cargo build', 'env FOO=1 cargo build', 'nice -n 5 cargo build', 'timeout 600 cargo test', 'RUSTFLAGS="-C target-cpu=native" cargo build']) {
    assert.match(wrapped(command) ?? '', /build-shims/, command);
  }
  for (const command of ['time ls', 'timeout 5 /c/x/cargo.exe build', 'echo "timeout 5 cargo build"']) assert.equal(wrapped(command), null, command);
});

test('on Windows the resent PowerShell command reaches the shim from inside a script', { skip: !WIN }, () => {
  const { env } = stubMachine();
  const run = (command) => spawnSync('powershell.exe', ['-NoProfile', '-Command', command], { cwd: root, env, encoding: 'utf8' });
  const through = run(shimmedCommand('.\\b.cmd', 'PowerShell', undefined, '', root));
  assert.match(through.stdout, /stub cargo build held=true/, through.stderr);
});

test('PowerShell scripts and batch files are wrapped in PowerShell syntax', () => {
  for (const command of ['.\\b.ps1', '& .\\b.ps1', 'pwsh -File b.ps1', 'powershell -ExecutionPolicy Bypass -File .\\b.ps1', 'cmd /c b.cmd', '.\\b.cmd', 'npm run native', 'bash build.sh']) {
    assert.match(wrapped(command, 'PowerShell') ?? '', /^\$env:PATH = '.*build-shims;'/, command);
  }
});

test('scripts and commands that start no build the shims could catch are left alone', () => {
  for (const command of ['bash plain.sh', 'bash full.sh', 'bash missing.sh', 'cat build.sh', 'q code cargo --dir build.sh', 'npm run lint', 'npm run absent', 'npm install', 'ls -la', 'node -e "1"']) {
    assert.equal(wrapped(command), null, command);
  }
  assert.equal(wrapped('node spawned.mjs') === null, WIN, 'on Windows a shell-less spawn resolves cargo.exe alone, past every shim');
});

test('the hook blocks a script build once, reading the script from the call\'s own folder, and the resend passes', () => {
  const call = (command) => spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name: 'Bash', tool_input: { command }, cwd: root, session_id: 'S1' }), encoding: 'utf8' });
  const blocked = call('bash build.sh');
  assert.equal(blocked.status, 2, blocked.stderr);
  const resend = blocked.stderr.split('\n').find((l) => l.startsWith('export '));
  assert.match(resend, /build-shims.*; bash build\.sh$/);
  assert.equal(call(resend).status, 0);
  assert.equal(call('bash plain.sh').status, 0);
});

// A stub cargo ahead of the real one, and a build budget of its own: what the shim reaches when it looks for cargo.
function stubMachine() {
  const bin = join(root, 'stub-bin');
  const probe = file('stub-bin/probe.mjs', "if (process.argv[2] !== 'metadata') console.log(`stub cargo ${process.argv[2]} held=${Boolean(process.env.CLAUDE_KIT_BUILD_HELD)}`);");
  const node = process.execPath.replace(/\\/g, '/');
  const stub = file('stub-bin/cargo', `#!/bin/sh\nexec "${node}" "${probe.replace(/\\/g, '/')}" "$@"\n`);
  chmodSync(stub, 0o755);
  if (WIN) file('stub-bin/cargo.cmd', `@"${process.execPath}" "${probe}" %*\r\n`);
  const env = {
    ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUILD_SLOT_DIR: join(root, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(root, 'budget.json'),
    CLAUDE_KIT_BUG_STORE: join(root, 'no-store'), CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5', CLAUDE_KIT_PHYSICAL_CORES: '16', CLAUDE_KIT_COMMIT_FREE_BYTES: String(2 ** 40),
  };
  delete env.CLAUDE_KIT_BUILD_HELD;
  return { env, stub };
}

test('the resent command reaches the shim from inside the script, the shim finds the real cargo, and a full path still runs it', () => {
  const { env, stub } = stubMachine();
  const bash = WIN ? resolveGitBash() : 'bash';
  const run = (command) => spawnSync(bash, ['-c', command], { cwd: root, env, encoding: 'utf8' });
  const through = run(wrapped('bash build.sh'));
  assert.match(through.stdout, /stub cargo build held=true/, through.stderr);
  assert.match(run('bash build.sh').stdout, /held=false/, 'control: without the prefix the script reaches cargo directly');
  const full = run(wrapped(`"${stub.replace(/\\/g, '/')}" build`));
  assert.match(full.stdout, /stub cargo build held=false/, full.stderr);
});
