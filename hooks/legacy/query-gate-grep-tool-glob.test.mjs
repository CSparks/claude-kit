#!/usr/bin/env node
// query-gate-grep-tool-glob.test.mjs — KIT-T1667: the Grep tool over a directory is judged the same whatever shape its glob
// takes, from its own checkout or another: a plain `t*.txt`, a brace `t{1,2}.txt`, a `*.cpp` and no glob are each refused. A
// directory the index does not cover (another checkout, gitignored target/) is q code --dir's, so the non-indexed-extension
// allowance no longer lets a plain glob over it through. A scratch directory outside every repo still passes.
// Run: node hooks/query-gate-grep-tool-glob.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-grep-tool-glob');
const REFUSED = 2;

try {
  const repo = adopted(false);
  writeFileSync(join(repo, '.gitignore'), 'target/\n');
  mkdirSync(join(repo, 'target'));
  mkdirSync(join(repo, 'src'));
  for (const name of ['t1.txt', 't2.txt']) writeFileSync(join(repo, 'target', name), 'x passed\n');
  writeFileSync(join(repo, 'src', 'a.cpp'), 'int a;\n');
  const other = adopted(false);
  const grep = (input, cwd) => hook('query-gate.mjs', { tool_name: 'Grep', tool_input: { pattern: 'passed|FAIL', output_mode: 'content', ...input } }, cwd);

  for (const [where, cwd] of [['its own checkout', repo], ['another checkout', other]]) {
    for (const dir of ['target', 'src']) {
      const path = join(repo, dir);
      for (const glob of [undefined, 't*.txt', 't{1,2}.txt', '*.cpp']) {
        const r = grep({ path, ...(glob ? { glob } : {}) }, cwd);
        ok(`from ${where}: Grep tool over ${dir}/ with ${glob ? `glob ${glob}` : 'no glob'} is refused`, r.code === REFUSED);
      }
    }
  }
  const refusal = grep({ path: join(repo, 'target'), glob: 't*.txt' }, other).out;
  ok('the refusal names the q code --dir equivalent for that directory', refusal.includes('--dir') && refusal.includes('target'));
  const scratch = tmpDir('qg-glob-scratch-');
  writeFileSync(join(scratch, 't1.txt'), 'x passed\n');
  ok('control: a scratch directory outside every repo with a plain glob still passes', grep({ path: scratch, glob: 't*.txt' }, other).code === 0);
} finally {
  cleanup();
}
done();
