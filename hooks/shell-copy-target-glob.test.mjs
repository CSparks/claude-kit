#!/usr/bin/env node
// shell-copy-target-glob.test.mjs — KIT-T1890. A cp whose source is a glob after a literal start (`agents/*.md`) copies
// FROM the repo into the last operand: the destination stays proven and each match lands at <directory>/<any name>. The
// copy into target/ or scratch passes; the same glob copy into the repo, a glob destination, a glob -t value, a glob that
// starts the word, and mv of a glob stay blocked.
// Run: node hooks/shell-copy-target-glob.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { copyTargets } from './lib/shell-copy-target.mjs';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('shell-copy-target-glob');
const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
const BLOCK = 2;
const PASS = 0;

try {
  const repo = tmpDir('kit-copyglob-');
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'), { recursive: true });
  for (const file of ['agents/a.md', 'agents/b.md', 'src/a.rs']) {
    mkdirSync(join(repo, file, '..'), { recursive: true });
    writeFileSync(join(repo, file), 'x\n');
  }
  const scratch = tmpDir('kit-copyglob-scratch-').replace(/\\/g, '/');
  const gate = (command) => spawnSync(process.execPath, [HOOK], { cwd: repo, input: JSON.stringify({ tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' }).status;
  const allows = (name, command) => ok(`allows ${name}`, gate(command) === PASS);
  const blocks = (name, command) => ok(`blocks ${name}`, gate(command) === BLOCK);

  allows('the incident: a glob of agent files into target/', 'cp agents/*.md target/t1888/tree/agents/');
  allows('a glob into a target/ folder named without a slash', 'cp agents/*.md target/t1888/agents');
  allows('a glob beside a literal source into scratch', `cp src/a.rs agents/*.md ${scratch}/`);
  allows('a recursive glob into target/', 'cp -r agents/* target/backup/');
  allows('a glob with -t into target/', 'cp -t target/out/ agents/*.md');
  blocks('a glob of scratch files into the repo', `cp ${scratch}/*.md agents/`);
  blocks('a glob into a source file', 'cp target/*.rs src/a.rs');
  blocks('a glob as the destination', 'cp src/a.rs agents/*.md');
  blocks('a glob as the -t directory', 'cp -t agents/* target/x.md');
  blocks('a glob that starts the word (a match may read as an option)', 'cp *.md target/out/');
  blocks('mv of a glob (it removes the sources)', 'mv agents/*.md target/out/');
  blocks('a glob beside a variable', 'cp agents/*.md "$UNSET/out/"');

  const proven = (args) => copyTargets('cp', args).proven;
  const incident = proven('agents/*.md target/t/');
  ok('unit: the destination is the directory', incident?.destination === 'target/t');
  ok('unit: the glob lands at <directory>/<any name>', incident?.landings.join() === 'target/t/any.rs' && incident.under.includes('target/t/any.rs'));
  ok('unit: a pair keeps its destination judged too', proven('agents/*.md target/t')?.destination === 'target/t');
  ok('unit: a quoted glob is a literal name, not expanded', proven('"agents/*.md" target/t/')?.landings.join() === 'target/t/*.md');
  ok('unit: mv of a glob is unproven', copyTargets('mv', 'agents/*.md target/t/').proven === null);
} finally {
  cleanup();
}
done();
