// exec git output buffer (KIT-T1875): git() and gitTry() read an output over Node's 1 MiB default, so a `git status` of a
// checkout with many untracked files no longer fails with ENOBUFS and refuses the hand-write check.
// Run: node hooks/exec-buffer.test.mjs

import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';
import { git, gitTry } from './lib/exec.mjs';

const { ok, done } = reporter('exec-buffer');
const NODE_DEFAULT_BUFFER = 1024 * 1024;
const BIG = 3 * NODE_DEFAULT_BUFFER;

try {
  const dir = tmpDir('exec-buffer-');
  execFileSync('git', ['init', '-q'], { cwd: dir });
  writeFileSync(join(dir, 'big.txt'), 'x'.repeat(BIG));
  const blob = git(['hash-object', '-w', 'big.txt'], dir).trim();
  const tried = gitTry(['cat-file', 'blob', blob], dir);
  ok('gitTry reads an output three times the Node default', tried.ok && tried.out.length === BIG, tried.ok ? '' : tried.out);
  ok('git reads it too', git(['cat-file', 'blob', blob], dir).length === BIG);
  ok('control: a failing git call still reports failure', !gitTry(['cat-file', 'blob', 'deadbeef'], dir).ok);
} finally {
  cleanup();
}
done();
