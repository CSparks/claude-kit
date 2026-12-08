// ui-dist.test.mjs — the committed web UI build is never older than its sources (KIT-T291). The published runtime serves ui/dist
// as committed, so a source change without `npm run ui:build` ships the old UI. Run: node --test scripts/ui-dist.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { distIsStale, sourcesHash, writeDistHash } from './ui-sources.mjs';

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');

function copy() {
  const dir = mkdtempSync(join(tmpdir(), 'kit-ui-'));
  cpSync(join(UI, 'src'), join(dir, 'src'), { recursive: true });
  for (const f of ['index.html', 'package.json']) cpSync(join(UI, f), join(dir, f));
  mkdirSync(join(dir, 'dist'));
  return dir;
}

test('the committed ui/dist was built from the committed sources (run `npm run ui:build` and commit ui/dist when this fails)', () => {
  assert.equal(distIsStale(UI), false);
});

test('a changed source makes the build stale, a rebuild clears it, line endings do not matter', () => {
  const dir = copy();
  try {
    writeDistHash(dir);
    assert.equal(distIsStale(dir), false);
    const page = join(dir, 'src', 'App.tsx');
    const text = readFileSync(page, 'utf8');
    writeFileSync(page, text.replace(/\r?\n/g, '\r\n'));
    assert.equal(distIsStale(dir), false, 'CRLF is the same source');
    writeFileSync(page, `${text}\n// changed\n`);
    assert.equal(distIsStale(dir), true);
    writeDistHash(dir);
    assert.equal(distIsStale(dir), false);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('a missing fingerprint is stale, and a test file under src does not count', () => {
  const dir = copy();
  try {
    assert.equal(distIsStale(dir), true);
    const before = sourcesHash(dir);
    writeFileSync(join(dir, 'src', 'lib', 'extra.test.mjs'), 'x');
    assert.equal(sourcesHash(dir), before);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
