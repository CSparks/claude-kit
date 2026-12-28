// The work store's verbs record what they write; no other process does.
import './lib/under-test.mjs';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = fileURLToPath(new URL('.', import.meta.url));
const CAP = join(HERE, '..', 'scripts', 'cap.mjs');

test('cap records each store file it writes, and a script of anyone else records none', () => {
  const dir = mkdtempSync(join(tmpdir(), 'store-record-'));
  try {
    mkdirSync(join(dir, '.ai', 'inbox'), { recursive: true });
    writeFileSync(join(dir, '.ai', 'config.yml'), 'key: T\n');
    execFileSync('git', ['init', '-q', dir]);
    const env = { ...process.env, CLAUDE_KIT_TURN_STATE: join(dir, 'state'), CLAUDE_KIT_REGISTRY: join(dir, 'registry.json') };
    const records = join(dir, 'state', 'store-writes.jsonl');
    const script = join(dir, 'mine.mjs');
    writeFileSync(script, `import ${JSON.stringify(pathToFileURL(join(HERE, 'lib', 'paths.mjs')).href)};\nimport { writeFileSync } from 'node:fs';\nwriteFileSync(${JSON.stringify(join(dir, '.ai', 'inbox', 'mine.md'))}, 'by hand');\n`);
    execFileSync(process.execPath, [script], { cwd: dir, env });
    assert.equal(existsSync(records), false, 'a script of anyone else records nothing');
    execFileSync(process.execPath, [CAP, 'a recorded note'], { cwd: dir, env, stdio: 'ignore' });
    const held = readFileSync(records, 'utf8').trim().split('\n').map((line) => JSON.parse(line));
    assert.ok(held.some((r) => r.p.includes('/.ai/inbox/') && r.b === null && r.a && r.h), JSON.stringify(held));
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
