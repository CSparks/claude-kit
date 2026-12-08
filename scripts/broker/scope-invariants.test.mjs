// scope-invariants.test.mjs — the broker is scoped to ONE checkout directory and Cargo only (KIT-D097).
// (a) no broker module builds a lock, queue or state path outside the checkout: a machine-wide
//     location (home dir, temp dir, ~/.claude, an env-var directory) would make checkouts wait on each other.
//     The exceptions are the machine build slot (KIT-D105, build-slot-dir.mjs) and a short list of tool and config lookups (LOOKUPS).
// (b) the behavioural twin is push-race.test.mjs: two checkouts of one remote land at once, neither waits.
// (c) a checkout without a tracked Cargo.toml is never brokered: the daemon and submit refuse it.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { cargoScopeRefusal } from './cargo-scope.mjs';
import { commitOnMain, fixture } from './patchkit.mjs';

const DIR = import.meta.dirname;
const OUTSIDE_CHECKOUT = [/homedir/, /tmpdir/, /['"`]\.claude['"`/]/, /process\.env\.\w*(DIR|PATH|HOME|ROOT|LOCK)\b/, /USERPROFILE|APPDATA|XDG_/];

// Module → why a path outside the checkout is acceptable. Never a lock, queue or state file.
const EXEMPT = {
  'git.mjs': 'scratch log of one pulsing git call, deleted when the call ends',
  'testkit.mjs': 'test support, not a broker module',
};

const brokerModules = () => readdirSync(DIR).filter((f) => f.endsWith('.mjs') && !f.endsWith('.test.mjs') && !(f in EXEMPT));

// KIT-D105, KIT-D135: the machine build budget is the one cross-directory state. Exactly the lines that name its
// directory and its config file (the homedir import and the path definition, in two modules) may leave the checkout.
const SLOT_EXCEPTION = {
  'build-slot-dir.mjs': [/^import \{ homedir \}/, /^export const slotDir = /],
  'build-budget.mjs': [/^import \{ availableParallelism, homedir,/, /^export const budgetConfigPath = /],
};

// Modules that read a location outside the checkout to find a tool or a config, or hold one scratch file for one call. Each
// pattern names exactly the lines allowed; none of them is a lock, queue or state path.
const LOOKUPS = {
  'detached-run.mjs': { why: 'puts the shim folder ahead of the inherited PATH in the child run\'s environment', lines: [/PATH: `\$\{SHIM_DIR\}/] },
  'git-bash.mjs': { why: 'looks for the Git for Windows install through PATH and the program folders', lines: [/env\.LOCALAPPDATA/, /^export function resolveGitBash\(/] },
  'manifest-config.mjs': { why: 'reads the cargo home config files to warn about a config cargo will not load', lines: [/^import \{ homedir \}/, /^export function unloadedConfigs\(/] },
  'push-gate.mjs': { why: 'one stdin scratch file named by its pid, deleted when the pre-push hook call ends', lines: [/^import \{ tmpdir \}/, /const stdinPath = /] },
  'shim-path.mjs': { why: 'looks for the real tool in the cargo home bin folder', lines: [/const cargoHome = /] },
  'test-exe-copy.mjs': { why: 'reads the cargo home config files to see whether a test runner is already set', lines: [/^import \{ homedir \}/, /^export function withCopyRunner\(/] },
};
const lookupAllowed = Object.fromEntries(Object.entries(LOOKUPS).map(([f, { lines }]) => [f, lines]));

const outsideHits = (modules, allowed = {}) => {
  const hits = [];
  for (const f of modules) {
    readFileSync(join(DIR, f), 'utf8').split('\n').forEach((line, i) => {
      if (/^\s*\/\//.test(line) || (allowed[f] || []).some((re) => re.test(line))) return;
      for (const re of OUTSIDE_CHECKOUT) if (re.test(line)) hits.push(`${f}:${i + 1}: ${line.trim().slice(0, 100)}`);
    });
  }
  return hits;
};

test('no broker module builds a lock, queue or state path outside the checkout, except the machine build slot (KIT-D105)', () => {
  assert.deepEqual(outsideHits(brokerModules(), { ...SLOT_EXCEPTION, ...lookupAllowed }), []);
});

test('the lookup list is exactly the six modules and their lines, each with its reason, nothing wider', () => {
  assert.deepEqual(Object.keys(LOOKUPS), ['detached-run.mjs', 'git-bash.mjs', 'manifest-config.mjs', 'push-gate.mjs', 'shim-path.mjs', 'test-exe-copy.mjs']);
  for (const [f, { why, lines }] of Object.entries(LOOKUPS)) {
    assert.ok(why.length > 0, `${f} states its reason`);
    const hit = new Set(outsideHits([f]).map((h) => h.split(':')[1]));
    assert.equal(hit.size, lines.length, `without the list ${f} hits only its listed lines`);
  }
});

test('the slot exception is exactly the budget modules and their directory lines, nothing wider', () => {
  const excepted = Object.keys(SLOT_EXCEPTION);
  assert.deepEqual(excepted, ['build-slot-dir.mjs', 'build-budget.mjs']);
  for (const f of excepted) {
    const lines = new Set(outsideHits([f]).map((h) => h.split(':')[1]));
    assert.equal(lines.size, SLOT_EXCEPTION[f].length, `without the exception ${f} hits only its directory lines`);
  }
  assert.deepEqual(outsideHits(brokerModules().filter((f) => !excepted.includes(f) && !(f in LOOKUPS))), [], 'every other module has no exception');
});

test('negative control: a second path outside the checkout in the slot module is flagged', () => {
  const extra = "const state = join(homedir(), '.claude', 'other-state');";
  assert.ok(OUTSIDE_CHECKOUT.some((re) => re.test(extra)));
  assert.ok(!Object.values(SLOT_EXCEPTION).flat().some((re) => re.test(extra)));
});

test('negative control: the scan flags a machine-wide lock directory', () => {
  const sample = "const dir = join(homedir(), '.claude', 'broker-push-locks');";
  assert.ok(OUTSIDE_CHECKOUT.some((re) => re.test(sample)));
  assert.ok(OUTSIDE_CHECKOUT.some((re) => re.test('const d = process.env.BROKER_LOCK_DIR;')));
  assert.ok(!OUTSIDE_CHECKOUT.some((re) => re.test("const p = join(cfg.targetDir, 'broker', 'broker.lock');")));
});

// A broker never rewrites the remote: no force, mirror or delete push, and no +refspec, so no checkout's commit is orphaned.
const REWRITES_REMOTE = [/--force/, /--mirror/, /--delete/, /['"]-f['"]/, /['"`]\+[\w/.{}$:-]*:/, /['"`]\+HEAD/, /['"`]\+refs\//];

test('no broker module pushes with force, mirror, delete or a +refspec', () => {
  const hits = [];
  for (const f of brokerModules()) {
    readFileSync(join(DIR, f), 'utf8').split('\n').forEach((line, i) => {
      if (/^\s*\/\//.test(line) || !/['"`]push['"`]/.test(line)) return;
      for (const re of REWRITES_REMOTE) if (re.test(line)) hits.push(`${f}:${i + 1}: ${line.trim().slice(0, 100)}`);
    });
  }
  assert.deepEqual(hits, []);
});

test('negative control: the push scan flags force, force-with-lease, -f and +refspec pushes', () => {
  const samples = ["git(['push', '--force', remote, branch], cwd)", "git(['push', '--force-with-lease', remote], cwd)", "git(['push', '-f', remote], cwd)", "git(['push', remote, `+HEAD:refs/heads/${branch}`], cwd)", "git(['push', remote, '+main:main'], cwd)"];
  for (const line of samples) assert.ok(REWRITES_REMOTE.some((re) => re.test(line)), line);
  assert.ok(!REWRITES_REMOTE.some((re) => re.test("gitLong(['push', remote, `HEAD:refs/heads/${branch}`], cwd, env)")));
});

const BROKER = join(DIR, 'broker.mjs');
const SUBMIT = join(DIR, 'submit.mjs');
const strictEnv = () => {
  const env = { ...process.env, BROKER_NO_AUTOSTART: '1' };
  delete env.BROKER_ALLOW_NON_CARGO;
  return env;
};

test('a repo with a broker: block and no tracked Cargo.toml is refused by the daemon and by submit', () => {
  const s = fixture();
  try {
    assert.match(cargoScopeRefusal(s.root, {}), /no tracked Cargo\.toml .*Cargo workspaces only/);
    const daemon = spawnSync(process.execPath, [BROKER, '--once', '--root', s.root], { encoding: 'utf8', env: strictEnv(), timeout: 20000 });
    assert.equal(daemon.status, 2, daemon.stderr);
    assert.match(daemon.stderr, /broker: no tracked Cargo\.toml/);
    const submit = spawnSync(process.execPath, [SUBMIT, '--no-patch', '--ticket', 'T-1', '--root', s.root], { encoding: 'utf8', env: strictEnv(), timeout: 20000, input: '' });
    assert.equal(submit.status, 2, submit.stderr);
    assert.match(submit.stderr, /submit: no tracked Cargo\.toml/);
  } finally { s.done(); }
});

test('control: the same checkout with a tracked Cargo.toml is brokered', () => {
  const s = fixture();
  try {
    writeFileSync(join(s.root, '.gitignore'), 'target/\n');
    commitOnMain(s.root, 'Cargo.toml', '[workspace]\nmembers = []\n', 'add workspace');
    assert.equal(cargoScopeRefusal(s.root, {}), null);
    const daemon = spawnSync(process.execPath, [BROKER, '--once', '--root', s.root], { encoding: 'utf8', env: strictEnv(), timeout: 20000 });
    assert.equal(daemon.status, 0, daemon.stderr);
  } finally { s.done(); }
});
