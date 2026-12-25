#!/usr/bin/env node
// source-shell-gate-outside-repo.test.mjs — KIT-T1794, KIT-T1796: a heredoc that writes a source-extension file into an
// EXISTING folder outside every repo (spaces in the path, MSYS or Windows style) passes. A write behind a `cd` into a folder
// that does not exist is judged where the command starts, so it blocks, and the block says the folder does not exist.
// No exception is made for a cd that looks certain to fail: Git Bash has `cd /usr` and `cd /d`, PowerShell expands wildcards in a
// quoted target, and a `||` can skip the cd while the write runs.
// Run: node hooks/source-shell-gate-outside-repo.test.mjs

import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { touchHarness } from '../source-shell-gate-touch-harness.mjs';

const { repo, run, check, expectPass, expectBlock, finish } = touchHarness();
const outside = mkdtempSync(join(tmpdir(), 'kit-outside-'));

try {
  const folder = join(outside, 'rsch libs').replace(/\\/g, '/');
  mkdirSync(folder, { recursive: true });
  const msys = folder.replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`);
  const missing = `${msys}/missing`;
  const root = repo.replace(/\\/g, '/');
  const SCRIPT = 'import fs from "node:fs";\nimport path from "node:path";\nconst [src, outDir] = process.argv.slice(2);\nfs.mkdirSync(outDir, { recursive: true });\nfs.writeFileSync(path.join(outDir, `img${src.length}.jpg`), fs.readFileSync(src));';
  const writer = (path) => `cat > ${path} <<'EOF'\n${SCRIPT}\nEOF`;
  const loop = 'for n in Super8 DaysInn; do echo "== $n"; node extjpg.mjs "../rsch/w_$n.pdf" "../rsch/img_$n"; done';

  const PASS = [
    ['a quoted MSYS cd into an existing outside folder with a space, a write-API script, then a loop that runs it', `cd "${msys}" && ${writer('extjpg.mjs')}\n${loop}`],
    ['a quoted Windows-style cd into an existing outside folder with a space', `cd "${folder}" && ${writer('extjpg.mjs')}`],
    ['a single-quoted cd into an existing outside folder with a space', `cd '${msys}' && ${writer('extjpg.mjs')}`],
    ['the same script by an absolute path with a space', `${writer(`"${folder}/extjpg.mjs"`)}\nnode "${folder}/extjpg.mjs" a.pdf out`],
  ];
  for (const [name, command] of PASS) expectPass(name, command);

  const BLOCK = [
    ['the reported command: a cd into a missing outside folder, then the heredoc', `cd "${missing}" && ${writer('extjpg.mjs')}`],
    ['a missing outside folder, a chain of && segments after the cd', `cd "${missing}" && echo go && ${writer('extjpg.mjs')}`],
    ['a missing outside folder given as a Windows path', `cd "${folder}/missing" && ${writer('extjpg.mjs')}`],
    ['the write-API script written and run in the repo', `${writer('extjpg.mjs')}\n${loop}`],
    ['a missing outside folder, then ; so the heredoc runs in the repo', `cd "${missing}"; ${writer('extjpg.mjs')}`],
    ['a missing outside folder, then || so the heredoc runs in the repo', `cd "${missing}" || ${writer('extjpg.mjs')}`],
    ['a missing folder inside the repo, then the heredoc', `cd ${root}/src/never-made && ${writer('extjpg.mjs')}`],
    ['a missing outside folder, then a segment after ; in the repo', `cd "${missing}" && echo go; ${writer('extjpg.mjs')}`],
    ['a cd that a || before it skips, then the write (the cd never runs, the write does)', `true || cd "${missing}" && ${writer('extjpg.mjs')}`],
    ['a cd that is not the first step', `echo go && cd "${missing}" && ${writer('extjpg.mjs')}`],
    ['a || after the cd chain: the write runs when the cd fails', `cd "${missing}" && echo go || ${writer('extjpg.mjs')}`],
    ['a mkdir -p of the folder before the cd', `mkdir -p "${missing}/a" && cd "${missing}" && ${writer('extjpg.mjs')}`],
    ['a cd with an extra argument', `cd "${missing}" extra && ${writer('extjpg.mjs')}`],
    ['a cd whose target holds a variable', `cd "${missing}/$X" && ${writer('extjpg.mjs')}`],
    ['a cd whose target holds a command substitution', `cd "${missing}/$(echo a)" && ${writer('extjpg.mjs')}`],
    ['a cd whose target holds a backtick substitution', `cd "${missing}/\`echo a\`" && ${writer('extjpg.mjs')}`],
    ['a cd whose target is a glob', `cd ${missing}/* && ${writer('extjpg.mjs')}`],
    ['a cd to a tilde path', `cd ~/never-made-kit-dir && ${writer('extjpg.mjs')}`],
    ['a cd to the previous folder', `cd - && ${writer('extjpg.mjs')}`],
    ['a cd with an escaped character', `cd ${missing.replace(/ /g, '\\ ')} && ${writer('extjpg.mjs')}`],
    ['a cd with a redirect', `cd "${missing}" 2>/dev/null && ${writer('extjpg.mjs')}`],
    ['a cd with a trailing comment', `cd "${missing}" # there\n${writer('extjpg.mjs')}`],
    ['a cd to a relative name (CDPATH may find it)', `cd never-made-kit-dir && ${writer('extjpg.mjs')}`],
    ['a nested bash -c write that runs after a ; behind the failed cd', `cd "${missing}" && echo go; bash -c 'echo go; echo x > extjpg.mjs'`],
    ['Git Bash: cd /usr exists there, the gate sees a path that is missing on Windows', `cd /usr && ${writer('extjpg.mjs')}`],
    ['Git Bash: cd /d exists there (the drive), the gate sees a path that is missing', `cd /d && ${writer('extjpg.mjs')}`],
  ];
  for (const [name, command] of BLOCK) expectBlock(name, command);

  expectBlock('PowerShell: a wildcard inside a quoted cd target expands to a folder that exists', `cd "${folder.slice(0, -2)}*"; 'x' > extjpg.mjs`, 'PowerShell');

  const note = run(`cd "${missing}" && ${writer('extjpg.mjs')}`).stderr;
  check('a block behind a cd into a missing folder says that folder does not exist and to create it first', /does not exist: create it first, then run the write/.test(note) && /missing does not exist/.test(note), note.slice(0, 200));
  const plain = run(writer('extjpg.mjs')).stderr;
  check('a block with no cd carries no missing-folder line', !/does not exist/.test(plain), plain.slice(0, 200));
} finally {
  rmSync(outside, { recursive: true, force: true });
  finish();
}
