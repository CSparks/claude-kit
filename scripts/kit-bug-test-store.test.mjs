// A test run that names no throwaway store is refused, never filed into the store the machine registry names
// (KIT-T2514). Every child gets a temp home whose registry names a fixture store, so no case can reach the real one.
// Run: node scripts/kit-bug-test-store.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const KIT = join(import.meta.dirname, '..');
const work = mkdtempSync(join(tmpdir(), 'kit-test-store-'));
const home = join(work, 'home');
const store = join(work, 'store');
const tickets = join(store, '.ai', 'tickets');
mkdirSync(tickets, { recursive: true });
mkdirSync(join(home, '.claude'), { recursive: true });
copyFileSync(join(KIT, '.ai', 'config.yml'), join(store, '.ai', 'config.yml'));
writeFileSync(join(home, '.claude', 'claude-kit-projects.json'), JSON.stringify({ projects: { 'claude-kit': store } }));

const FILE_ONE = `const { fileKitBug } = await import(${JSON.stringify(pathToFileURL(join(KIT, 'scripts', 'kit-bug.mjs')).href)});
fileKitBug({ shape: 'under:test', title: 'filed by a probe', detail: 'probe' });
`;
const script = (name, text) => { const path = join(work, name); writeFileSync(path, text); return path; };
const probeTest = script('probe.test.mjs', FILE_ONE);
const probePlain = script('probe.mjs', FILE_ONE);
// A test that imports no filing code itself and starts the filer as a child with its own environment.
const spawner = script('spawner.test.mjs', `await import(${JSON.stringify(pathToFileURL(join(KIT, 'hooks', 'lib', 'registry.mjs')).href)});
const { spawnSync } = await import('node:child_process');
const r = spawnSync(process.execPath, [${JSON.stringify(probePlain)}], { env: process.env, encoding: 'utf8' });
process.stderr.write(r.stderr);
`);

const UNNAMED = ['CLAUDE_KIT_BUG_STORE', 'CLAUDE_KIT_REGISTRY', 'CLAUDE_KIT_UNDER_TEST', 'NODE_TEST_CONTEXT'];
function run(path, extra = {}) {
  const env = { ...process.env, HOME: home, USERPROFILE: home, CLAUDE_KIT_CACHE_DIR: join(work, 'cache') };
  for (const name of UNNAMED) delete env[name];
  return spawnSync(process.execPath, [path], { env: { ...env, ...extra }, encoding: 'utf8' });
}
const filed = () => readdirSync(tickets).filter((n) => n.endsWith('.md') && n !== 'INDEX.md');
const empty = () => { for (const name of filed()) rmSync(join(tickets, name)); };

let failed = 0;
function test(name, fn) {
  empty();
  try { fn(); console.log(`ok - ${name}`); } catch (e) { failed++; console.error(`FAIL - ${name}\n${e.message}`); }
}

try {
  for (const [name, path, extra] of [
    ['a test file', probeTest, {}],
    ['a child of a test file', spawner, {}],
    ['a node test runner process', probePlain, { NODE_TEST_CONTEXT: 'child' }],
  ]) {
    test(`${name} that names no store is refused with a plain error`, () => {
      const r = run(path, extra);
      assert.deepEqual(filed(), [], 'it filed into the store the registry names');
      assert.match(r.stderr, /names no throwaway store/);
    });
  }
  test('a server a test starts carries no mark', () => {
    const server = script('server.test.mjs', `const { unmarked } = await import(${JSON.stringify(pathToFileURL(join(KIT, 'hooks', 'lib', 'under-test.mjs')).href)});
const { spawnSync } = await import('node:child_process');
const r = spawnSync(process.execPath, [${JSON.stringify(probePlain)}], { env: unmarked(process.env), encoding: 'utf8' });
process.stderr.write(r.stderr);
`);
    const r = run(server);
    assert.equal(filed().length, 1, r.stderr);
  });
  test('a test file that names its store files into it', () => {
    run(probeTest, { CLAUDE_KIT_BUG_STORE: store });
    assert.equal(filed().length, 1);
  });
  test('a run that is no test still files into the store the registry names', () => {
    const r = run(probePlain);
    assert.equal(filed().length, 1, r.stderr);
  });
} finally {
  rmSync(work, { recursive: true, force: true });
}
process.exit(failed ? 1 : 0);
