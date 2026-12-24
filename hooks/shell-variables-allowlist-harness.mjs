// Shared setup of the shell-variables-allowlist suites (KIT-T1080, T1081, T1082): a throwaway adopted repo, a scratch
// directory with a space in its name, and the gate calls. The suites are split so each finishes inside one foreground call.
//
//   allowlistHarness(name) -> { ok, finish, gate, bashCopy, blocked, passes, repo, scratch, BLOCK, PASS }
//     gate(command, tool) -> the exit status of the source gate; blocked/passes(shell, label, [[name, middle]]) judge a copy
//     through a variable with `middle` between its assignment and the copy; finish() removes the repo and prints the totals

import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnHookChecked } from './spawn-hook-checked.mjs';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';

const HOOKS = fileURLToPath(new URL('.', import.meta.url));
const BLOCK = 2;
const PASS = 0;

export function allowlistHarness(name) {
  const { ok, done } = reporter(name);
  const repo = tmpDir('kit-allowlist-');
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'), { recursive: true });
  const scratch = tmpDir('kit scratch ').replace(/\\/g, '/');
  mkdirSync(join(scratch, 'after'));
  for (const script of ['run.sh', 'after/run.sh']) writeFileSync(join(scratch, script), 'true\n');
  mkdirSync(join(scratch, 'base'));
  const gate = (command, tool) => spawnHookChecked(join(HOOKS, 'source-shell-gate.mjs'), { cwd: repo, input: JSON.stringify({ tool_name: tool, tool_input: { command } }), encoding: 'utf8' }).status;
  const bashCopy = (middle) => gate(`SP="${scratch}"; ${middle}; cp src/a.cpp "$SP/b.cpp"`, 'Bash');
  const powershellCopy = (middle) => gate(`$sp = "${scratch}"; ${middle}; Copy-Item src/a.cpp "$sp\\b.cpp"`, 'PowerShell');
  const copy = (shell) => (shell === 'bash' ? bashCopy : powershellCopy);
  const blocked = (shell, label, cases) => cases.forEach(([title, middle]) => ok(`${label} stays blocked: ${title}`, copy(shell)(middle) === BLOCK));
  const passes = (shell, label, cases) => cases.forEach(([title, middle]) => ok(`${label} passes: ${title}`, copy(shell)(middle) === PASS));
  return { ok, gate, bashCopy, blocked, passes, repo, scratch, BLOCK, PASS, finish: () => { cleanup(); done(); } };
}
