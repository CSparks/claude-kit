#!/usr/bin/env node
// test-exe-in-place-gate (KIT-T1802): a CMake test program started in place keeps its file locked for the whole run, so
// every other writer's link of that target fails (LNK1168). The gate refuses the in-place start and prints the
// copy-and-run command (scripts/broker/test-exe-copy.mjs); a copy, a list or help call, a build and any other exe pass.
// Run: node hooks/test-exe-in-place-gate.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { HOOKS, adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('test-exe-in-place-gate');
const GATE = 'test-exe-in-place-gate.mjs';
const BROKER = join(HOOKS, '..', 'scripts', 'broker').replace(/\\/g, '/');

const touch = (file, text = '') => { mkdirSync(join(file, '..'), { recursive: true }); writeFileSync(file, text); };

try {
  const wiring = JSON.parse(readFileSync(join(HOOKS, 'hooks.json'), 'utf8'));
  const wired = wiring.hooks.PreToolUse.find((e) => e.hooks.some((h) => h.command.includes(GATE)));
  ok('the gate is wired for Bash and PowerShell', Boolean(wired) && /Bash/.test(wired.matcher) && /PowerShell/.test(wired.matcher));

  const lay = (d) => {
    // A Visual Studio layout: the target folder holds <target>.dir and the CTest registration, the exe sits in a config folder.
    touch(join(d, 'build', 'CMakeCache.txt'));
    touch(join(d, 'build', 'tests', 'GrooveGrid_Tests.dir', 'marker'));
    touch(join(d, 'build', 'tests', 'CTestTestfile.cmake'), 'include("GrooveGrid_Tests-b12d07c_include.cmake")\n');
    for (const name of ['GrooveGrid_Tests.exe', 'GrooveGrid_Tests-b2.exe', 'GrooveGrid_Tests.kitrun-12-ab.exe']) touch(join(d, 'build', 'tests', 'Debug', name));
    touch(join(d, 'build', 'tool.dir', 'marker'));
    touch(join(d, 'build', 'Debug', 'tool.exe'));
    // A Ninja layout: the exe sits in the target folder and the target's folder is under CMakeFiles.
    touch(join(d, 'build-ninja', 'CMakeCache.txt'));
    touch(join(d, 'build-ninja', 'tests', 'CMakeFiles', 'NinjaTests.dir', 'marker'));
    touch(join(d, 'build-ninja', 'tests', 'CTestTestfile.cmake'), 'add_test(all "NinjaTests")\n');
    touch(join(d, 'build-ninja', 'tests', 'NinjaTests'));
    touch(join(d, 'bin', 'plain.exe'));
  };
  const d = adopted(false);
  const root = d.replace(/\\/g, '/');
  lay(d);

  const run = (command, extra = {}) => hook(GATE, { tool_name: 'Bash', tool_input: { command, ...extra } }, d);
  const blocked = (r) => r.code === 2 && r.out.includes('test-exe-in-place');
  const EXE = 'build/tests/Debug/GrooveGrid_Tests.exe';

  const REFUSED = [
    ['a relative path with a test name', `${EXE} "XML round-trip*"`],
    ['an absolute path', `${root}/${EXE} "Chord*"`],
    ['a path after cd', 'cd build/tests && Debug/GrooveGrid_Tests.exe "Chord*"'],
    ['a path after &&', `echo start && ${EXE} "Chord*"`],
    ['a path after ;', `echo start; ${EXE}`],
    ['an environment prefix', `CATCH_ARGS=1 ${EXE} name`],
    ['a pipe into a filter', `${EXE} "~[benchmark]" 2>&1 | tail -20`],
    ['a loop body', `for n in a b; do ${EXE} "$n"; done`],
    ['a builds --run command', `builds --run "${EXE} name" --out target/t.txt --timeout 170 --tool-timeout 180`],
    ['a bash -c string', `bash -c '${EXE} name'`],
    ['the Ninja layout without an extension', 'build-ninja/tests/NinjaTests --order rand'],
    ['a ./ path', `./${EXE} name`],
  ];
  for (const [name, command] of REFUSED) {
    const r = run(command);
    ok(`blocks ${name}`, blocked(r), `exit=${r.code} ${r.out.slice(0, 160)}`);
  }

  const text = run(`${EXE} "XML round-trip*"`).out;
  ok('the block gives the copy-and-run command with the exe path and its arguments', text.includes(`node "${BROKER}/test-exe-copy.mjs" "${root}/${EXE}" "XML round-trip*"`), text);
  ok('the block gives the builds --run form for a run past 170 s', text.includes('builds --run "node \\"') && /test-exe-copy\.mjs/.test(text) && text.includes('--timeout 170'));
  ok('the block says what passes', /--list-tests/.test(text) && /a copy/.test(text));
  ok('the block names the exclusion check', text.includes('id: test-exe-in-place'));

  const PASSES = [
    ['a --list-tests call', `${EXE} --list-tests`],
    ['a --list-test-names-only call', `${EXE} "[chord]" --list-test-names-only`],
    ['a help call', `${EXE} -h`],
    ['a version call', `${EXE} --version`],
    ['a run of a copy named by hand', 'build/tests/Debug/GrooveGrid_Tests-b2.exe "Chord*"'],
    ['a run of the runner copy', 'build/tests/Debug/GrooveGrid_Tests.kitrun-12-ab.exe'],
    ['the copy runner itself', `node "${BROKER}/test-exe-copy.mjs" "${root}/${EXE}" name`],
    ['a CMake build', 'cmake --build build --config Debug --target GrooveGrid_Tests'],
    ['a listing of the exe', `ls -l ${EXE}`],
    ['a copy of the exe', `cp ${EXE} build/tests/Debug/GrooveGrid_Tests-b3.exe`],
    ['a search that names the exe', `q code "${EXE}"`],
    ['an echo of the path', `echo ${EXE}`],
    ['a CMake target that CTest does not register', 'build/Debug/tool.exe --run'],
    ['an exe outside any CMake build', 'bin/plain.exe'],
    ['a missing exe', 'build/tests/Debug/Nothing.exe'],
  ];
  for (const [name, command] of PASSES) {
    const r = run(command);
    ok(`passes ${name}`, r.code === 0, `exit=${r.code} ${r.out.slice(0, 160)}`);
  }

  const plain = tmpDir('kit-plain-');
  execFileSync('git', ['init', '-q'], { cwd: plain, stdio: 'ignore' });
  lay(plain);
  ok('a run in a repo the kit has not adopted passes', hook(GATE, { tool_name: 'Bash', tool_input: { command: `${EXE} name` } }, plain).code === 0);
} finally {
  cleanup();
}
done();
