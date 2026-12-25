#!/usr/bin/env node
// The duplicate-code scan on request (KIT-D224): the hook's settings, what it leaves out, and what it prints. The real
// jscpd cases are named as not run where it is not installed.
// Run: node scripts/duplicates.test.mjs

import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { ROOT, cleanup, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { nodeCli } from '../hooks/lib/exec.mjs';
import { ignoreGlobs, scanArgs } from './duplicates.mjs';

const { ok, done } = reporter('duplicates');
const SCRIPT = join(ROOT, 'scripts', 'duplicates.mjs');
const BLOCK_LINES = 30;
const block = (name) => `export function ${name}(rows) {\n${Array.from({ length: BLOCK_LINES }, (_, i) => `  const total${i} = rows.reduce((sum, row) => sum + row.value${i} * ${i}, ${i});`).join('\n')}\n  return total0;\n}\n`;

const file = (root, path, text) => {
  mkdirSync(join(root, path, '..'), { recursive: true });
  writeFileSync(join(root, path), text);
};
const scan = (folder, env = {}) => spawnSync(process.execPath, [SCRIPT, folder], { encoding: 'utf8', env: { ...process.env, ...env } });

try {
  const args = scanArgs('src', ['**/a/**', '**/*.md']).join(' ');
  ok('the hook\'s settings: threshold 5, 8 lines, 50 tokens', args.includes('--threshold 5 --min-lines 8 --min-tokens 50') && args.endsWith('--ignore **/a/**,**/*.md src'));

  const listed = tmpDir('kit-dup-globs-');
  file(listed, '.ai/config.yml', 'legacy_dir: old\n');
  file(listed, '.claude-kit-ignore.yaml', 'duplication:\n  - src/gen/**\n"*":\n  - "**/fixtures/*.ts"\nfile-length:\n  - src/big.ts\n');
  const globs = ignoreGlobs(listed);
  ok('left out: build folders, the legacy folder, data files and the listed exclusions', ['**/node_modules/**', '**/old/**', '**/*.json', '**/src/gen/**', '**/fixtures/*.ts']
    .every((glob) => globs.includes(glob)) && !globs.some((glob) => glob.includes('big.ts')));

  ok('a missing folder and no folder are not run', scan(join(listed, 'nowhere')).status === 2 && spawnSync(process.execPath, [SCRIPT], { encoding: 'utf8' }).status === 2);

  if (!nodeCli('jscpd', ROOT)) console.log('  not run: the scan cases, jscpd is not installed');
  else {
    const root = tmpDir('kit-dup-scan-');
    mkdirSync(join(root, '.git'));
    file(root, 'src/one.js', block('one'));
    file(root, 'src/two.js', block('two'));
    const copied = scan(join(root, 'src'));
    ok('copied code is printed with its files and exits 1',copied.status === 1 && /one\.js/.test(copied.stdout) && /two\.js/.test(copied.stdout) && /over the 5%/.test(copied.stdout));

    file(root, '.claude-kit-ignore.yaml', 'duplication:\n  - src/two.js\n');
    const excluded = scan(join(root, 'src'));
    ok('an exclusion written from the project root leaves its file out', excluded.status === 0 && !/two\.js/.test(excluded.stdout));
    ok('the project folder itself is scanned', scan(root).status === 0);
    mkdirSync(join(root, 'build'));
    ok('a folder the scan leaves out is named, not passed', scan(join(root, 'build')).status === 2);

    const vendored = tmpDir('kit-dup-vendored-');
    mkdirSync(join(vendored, '.git'));
    file(vendored, 'src/one.js', block('one'));
    file(vendored, 'src/node_modules/x/two.js', block('two'));
    file(vendored, 'src/dist/two.js', block('two'));
    const skipped = scan(join(vendored, 'src'));
    ok('a copy in a dependency or build folder is not compared', skipped.status === 0 && /within the 5%/.test(skipped.stdout));
  }
} finally {
  cleanup();
}
done();
