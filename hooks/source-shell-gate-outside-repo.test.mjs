#!/usr/bin/env node
// source-shell-gate-outside-repo.test.mjs — KIT-T1794: a research agent wrote a scratch script with
//   cd "/c/Users/Chris Sparks/rsch-libs" && cat > extjpg.mjs <<'EOF' ... EOF
// where the folder did not exist. The shell stops at the failed cd, so nothing is written; the gate judged the heredoc in the
// session repo and blocked it. A segment behind a `cd` into a missing folder outside every repo, joined by `&&`, never runs and
// passes; a missing folder inside the repo, a `;` after the cd and the same name written in the repo stay blocked.
// Run: node hooks/source-shell-gate-outside-repo.test.mjs

import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { touchHarness } from './source-shell-gate-touch-harness.mjs';

const { repo, expectPass, expectBlock, finish } = touchHarness();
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
    ['the same script by an absolute path with a space', `${writer(`"${folder}/extjpg.mjs"`)}\nnode "${folder}/extjpg.mjs" a.pdf out`],
    ['the reported command: a cd into a missing outside folder, then the heredoc (the shell stops at the cd)', `cd "${missing}" && ${writer('extjpg.mjs')}`],
    ['a missing outside folder, a chain of && segments after the cd', `cd "${missing}" && echo go && ${writer('extjpg.mjs')}`],
    ['a single-quoted literal target', `cd '${missing}' && ${writer('extjpg.mjs')}`],
    ['a missing outside folder given as a Windows path', `cd "${folder}/missing" && ${writer('extjpg.mjs')}`],
  ];
  for (const [name, command] of PASS) expectPass(name, command);

  const BLOCK = [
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
  ];
  for (const [name, command] of BLOCK) expectBlock(name, command);
} finally {
  rmSync(outside, { recursive: true, force: true });
  finish();
}
