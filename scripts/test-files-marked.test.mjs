// A test file that starts programs and names no store of its own must load hooks/lib/under-test.mjs, itself or through
// an import, or a hook it starts takes itself for a live one and files into the real kit store (KIT-T2514).
// Run: node scripts/test-files-marked.test.mjs
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';

const KIT = resolve(import.meta.dirname, '..');
const ROOTS = ['hooks', 'scripts', 'server'];
const MARK = join(KIT, 'hooks', 'lib', 'under-test.mjs');
const TEST_FILE = /\.test\.mjs$/;
const STARTS_PROGRAMS = /from\s+['"]node:child_process['"]|import\(\s*['"]node:child_process['"]/;
const NAMES_A_STORE = /CLAUDE_KIT_REGISTRY|CLAUDE_KIT_BUG_STORE|isolatedEnv|-harness\.mjs/;
const IMPORT = /(?:from\s+|import\s*\(\s*|import\s+)['"](\.{1,2}\/[^'"]+)['"]/g;

const read = (file) => readFileSync(file, 'utf8');
function loadsMark(file, seen = new Set()) {
  if (file === MARK) return true;
  if (seen.has(file) || !existsSync(file)) return false;
  seen.add(file);
  return [...read(file).matchAll(IMPORT)].some((m) => loadsMark(resolve(dirname(file), m[1]), seen));
}

const testFiles = ROOTS.flatMap((root) => readdirSync(join(KIT, root), { recursive: true })
  .filter((name) => TEST_FILE.test(name) && !name.includes('node_modules'))
  .map((name) => join(KIT, root, name)));
const starting = testFiles.filter((file) => STARTS_PROGRAMS.test(read(file)));
assert.ok(starting.length > 0, 'no test file starts a program; the scan is blind');

const unmarked = starting.filter((file) => !NAMES_A_STORE.test(read(file)) && !loadsMark(file)).map((file) => relative(KIT, file).replaceAll('\\', '/'));
assert.deepEqual(unmarked, [], `test files that start programs, name no store and do not load hooks/lib/under-test.mjs:\n${unmarked.join('\n')}`);
console.log(`test-files-marked: ${starting.length} files start programs, 1 passed, 0 failed`);
