#!/usr/bin/env node
// shell-copy-target-parents.test.mjs — KIT-T2106. `cp --parents <repo files> -t <dir>` reads the repo files and writes
// DIR/<source path>: a directory outside every repo makes it no source write, a directory inside the repo keeps the block, and
// a source path that can climb out of DIR (a `..`, an absolute path) or a --parents without -t stays unproven.
// Run: node hooks/shell-copy-target-parents.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { copyTargets } from './lib/shell-copy-target.mjs';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('shell-copy-target-parents');
const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
const BLOCK = 2;
const PASS = 0;

try {
  const repo = tmpDir('kit-copyparents-');
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'), { recursive: true });
  for (const file of ['src/a.cpp', 'dir/c.cpp', 'x.cpp']) {
    mkdirSync(join(repo, file, '..'), { recursive: true });
    writeFileSync(join(repo, file), 'int x;\n');
  }
  const scratch = tmpDir('kit-copyparents-scratch-').replace(/\\/g, '/');
  const gate = (command) => spawnSync(process.execPath, [HOOK], { cwd: repo, input: JSON.stringify({ tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' }).status;
  const allows = (name, command) => ok(`allows ${name}`, gate(command) === PASS);
  const blocks = (name, command) => ok(`blocks ${name}`, gate(command) === BLOCK);

  allows('the ticket shape: repo files, --parents, -t a directory outside every repo', `cp --parents src/a.cpp dir/c.cpp x.cpp -t ${scratch}`);
  allows('-t first, then --parents and the sources', `cp -t ${scratch} --parents src/a.cpp dir/c.cpp`);
  allows('--target-directory spelled out', `cp --parents --target-directory ${scratch} src/a.cpp`);
  allows('--target-directory=DIR', `cp --parents --target-directory=${scratch} src/a.cpp dir/c.cpp`);
  allows('--parents with a safe cluster', `cp -rv --parents src -t ${scratch}`);
  blocks('control: the same copy with -t inside the repo', 'cp --parents src/a.cpp dir/c.cpp -t src/');
  blocks('control: -t a repo directory that does not exist yet', 'cp --parents x.cpp -t keep/new');
  blocks('control: a source path that climbs out of the directory', `cp --parents dir/../x.cpp -t ${scratch}`);
  blocks('control: --parents with the directory as the last operand (no -t)', `cp --parents x.cpp dir/c.cpp ${scratch}`);
  blocks('control: --parents of a glob source', `cp --parents src/*.cpp -t ${scratch}`);
  blocks('control: --parents with an unknown option', `cp --parents -a x.cpp -t ${scratch}`);
  blocks('control: --parents of a write into the repo through a variable', 'cp --parents x.cpp -t "$UNSET"');
  blocks('control: mv has no --parents', `mv --parents x.cpp -t ${scratch}`);

  const proven = (tool, args) => copyTargets(tool, args).proven;
  const shape = proven('cp', `--parents src/a.cpp ./dir/c.cpp -t ${scratch}/`);
  ok('each source lands at DIR/<its whole path>', shape?.landings.join() === `${scratch}/src/a.cpp,${scratch}/dir/c.cpp`, JSON.stringify(shape));
  ok('the directory is judged too', shape?.directory === scratch);
  ok('--parents without -t is unproven', proven('cp', `--parents x.cpp ${scratch}`) === null);
  ok('a parent segment is unproven', proven('cp', `--parents a/../x.cpp -t ${scratch}`) === null);
  ok('an absolute or drive-lettered source is unproven', proven('cp', `--parents /repo/x.cpp -t ${scratch}`) === null && proven('cp', `--parents C:/repo/x.cpp -t ${scratch}`) === null);
  ok('a quoted --parents is no option', proven('cp', `"--parents" x.cpp -t ${scratch}`) === null);
} finally {
  cleanup();
}
done();
