// No hook file catches its own error and passes without a word (KIT-T2218): a catch reports through checkFault, says
// something, refuses, or is listed below with the reason that passing quietly is its intended answer.
// Run: node hooks/check-fault-swallow.test.mjs

import { spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { reporter } from './test-harness.mjs';

const { ok, done } = reporter('check-fault-swallow');
const HOOKS = fileURLToPath(new URL('.', import.meta.url));
const SPEAKS = /stderr|stdout|console\.|checkFault|\bfault\(|process\.exit\(2\)|\bthrow\b/;

// file -> how many of its catches answer quietly, and why each is right to.
const PARSE = 'a line or payload that does not parse, or a file that is not there, is skipped';
const PROBE = 'a probe of the disk, a process or git answers "no" when what it looks for is not there';
const RECORD = 'a best-effort record or ledger write never costs the call it follows';
const REFUSES = 'the catch refuses the call, or hands its error to the code that refuses';
const QUIET = {
  'agent-outcome.mjs': { count: 4, reason: PARSE },
  'block-once.mjs': { count: 3, reason: RECORD },
  'branch-guard.mjs': { count: 1, reason: PROBE },
  'code-graph.mjs': { count: 1, reason: 'a file that vanishes during the walk is skipped' },
  'commit-gate.mjs': { count: 1, reason: RECORD },
  'compat-core.mjs': { count: 5, reason: 'the launcher: unparsable text, and its own reporting, which has nowhere further to report' },
  'compat-run.mjs': { count: 1, reason: 'the launcher falls back to the core beside it' },
  'context7-ledger.mjs': { count: 2, reason: RECORD },
  'data-repo.mjs': { count: 2, reason: PROBE },
  'dispatch-agent-loaded.mjs': { count: 1, reason: PROBE },
  'dispatch-broker.mjs': { count: 3, reason: PROBE },
  'dispatch-compile-state.mjs': { count: 1, reason: PROBE },
  'dispatch-difficulty.mjs': { count: 1, reason: PROBE },
  'dispatch-escalation.mjs': { count: 1, reason: 'a repo with no submodules' },
  'dispatch-guard.mjs': { count: 2, reason: PROBE },
  'dispatch-target.mjs': { count: 2, reason: PROBE },
  'dispatch-tests.mjs': { count: 2, reason: PROBE },
  'dispatch-unattended.mjs': { count: 1, reason: PROBE },
  'flush.mjs': { count: 6, reason: 'no anchor, no inbox, no transcript or no store folder here' },
  'hand-write-detect.mjs': { count: 2, reason: REFUSES },
  'housekeeping.mjs': { count: 4, reason: 'no stamp, manifest, log or scratch folder here' },
  'kit-bug-dispatch-gate.mjs': { count: 1, reason: PARSE },
  'legacy-freeze-gate.mjs': { count: 1, reason: 'a file not there yet is judged from line 1' },
  'license-guard.mjs': { count: 3, reason: 'a licence lookup that cannot be made (offline, private package)' },
  'memory-link.mjs': { count: 8, reason: PROBE },
  'model-tag.mjs': { count: 5, reason: PROBE },
  'orient-unbounded.mjs': { count: 1, reason: 'no inbox folder' },
  'orient.mjs': { count: 2, reason: 'the cached copy and a repo that cannot be read are left out of the orientation' },
  'orphan-shells.mjs': { count: 5, reason: PARSE },
  'orphan-verify.mjs': { count: 7, reason: PARSE },
  'pre-write.mjs': { count: 2, reason: 'a file not there yet has no text before the edit' },
  'progress-store.mjs': { count: 3, reason: RECORD },
  'query-gate.mjs': { count: 3, reason: PROBE },
  'request-gate.mjs': { count: 7, reason: PARSE },
  'row-tag.mjs': { count: 1, reason: 'a sidechain with no readable meta file' },
  'shell-writes.mjs': { count: 2, reason: 'a file that vanished or cannot be read is not recorded' },
  'source-shell-gate.mjs': { count: 1, reason: REFUSES },
  'upstream-gate.mjs': { count: 2, reason: REFUSES },
  'wait-poll.mjs': { count: 1, reason: PROBE },
  'web-ui-ensure.mjs': { count: 1, reason: 'the web page is a convenience that is absent on a machine without it' },
  'workflow-gate.mjs': { count: 1, reason: 'a script file that cannot be read is the tool\'s own error' },
};

// The text from `open` to its matching closer.
function enclosed(source, open, [opener, closer]) {
  let depth = 1;
  let i = open + 1;
  for (; i < source.length && depth; i++) depth += source[i] === opener ? 1 : source[i] === closer ? -1 : 0;
  return source.slice(open + 1, i - 1);
}

export function quietCatches(source) {
  const rows = [];
  for (const m of source.matchAll(/\bcatch\s*(?:\([^)]*\))?\s*\{|\.catch\(/g)) {
    const pair = m[0].endsWith('{') ? '{}' : '()';
    const body = enclosed(source, m.index + m[0].length - 1, pair);
    if (!SPEAKS.test(body)) rows.push(source.slice(0, m.index).split('\n').length);
  }
  return rows;
}

ok('an empty catch is a swallow', quietCatches('try { a(); } catch {}').length === 1);
ok('a promise catch that passes is a swallow', quietCatches('main().catch(() => process.exit(0));').length === 1);
ok('a comment alone is a swallow', quietCatches('try { a(); } catch {\n  /* best-effort */\n}').length === 1);
ok('a reported fault is not', quietCatches("main().catch((e) => {\n  checkFault('a', 'b', e);\n});").length === 0);
ok('a refusal is not', quietCatches('try { a(); } catch { process.exit(2); }').length === 0);

// A name a catch passes to checkFault is one the file declares at its top level or imports: any other throws exactly
// when a check faults.
function unresolvedNames(source) {
  const declared = (name) => new RegExp(`^(?:export )?(?:const|let|var|async function|function) ${name}\\b|^import [^;]*?\\b${name}\\b[^;]*? from `, 'ms').test(source);
  const used = [...source.matchAll(/\bcheckFault\(([^)]*)\)/g)].flatMap((m) => m[1].split(',').slice(0, 2))
    .map((arg) => arg.trim()).filter((arg) => /^[A-Z][A-Z0-9_]*$/.test(arg));
  if (/\bpayload\(\)/.test(source)) used.push('payload');
  return [...new Set(used)].filter((name) => !declared(name));
}
ok('a check constant declared inside the try is caught', unresolvedNames("try { const CHECK = 'x'; } catch (e) { checkFault('a', CHECK, e); }").join() === 'CHECK');

const files = readdirSync(HOOKS).filter((n) => n.endsWith('.mjs') && !n.endsWith('.test.mjs') && !/harness|fixture/.test(n));
for (const name of files) {
  const source = readFileSync(join(HOOKS, name), 'utf8');
  if (/\bcheckFault\(/.test(source) && !/^import \{[^}]*\bcheckFault\b[^}]*\} from '\.\/lib\/check-fault\.mjs';/m.test(source)) {
    ok(`${name}: calls checkFault and does not import it`, false);
  }
  const missing = unresolvedNames(source);
  if (missing.length) ok(`${name}: a catch or payload read names what the file neither declares nor imports: ${missing.join(', ')}`, false);
  const parsed = spawnSync(process.execPath, ['--check', join(HOOKS, name)], { encoding: 'utf8' });
  if (parsed.status !== 0) ok(`${name}: does not parse: ${parsed.stderr.split('\n').slice(0, 5).join(' | ')}`, false);
  const lines = quietCatches(source);
  const allowed = QUIET[name]?.count ?? 0;
  if (lines.length !== allowed) {
    ok(`${name}: ${lines.length} quiet catch(es) at line(s) ${lines.join(', ')}, ${allowed} listed`, false);
  }
}
ok('every listed file exists and states its reason', Object.entries(QUIET).every(([name, { reason }]) => files.includes(name) && reason));
done();
