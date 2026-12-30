#!/usr/bin/env node
// A published copy holds the Rust programs or is not published, and one step goes back (KIT-T2283). The build is a stand-in
// that writes files; a release build from an export is the publish itself.
// Run: node scripts/publish-programs.test.mjs

import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { execFileSync, spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { currentRuntime, goBack, previousRuntime, publishRuntime } from './runtime-publish.mjs';
import { buildPrograms, missingPrograms, requiredPrograms } from './publish-programs.mjs';

let pass = 0;
let fail = 0;
const ok = (name, cond) => { if (cond) { pass++; console.log('  ok    ' + name); } else { fail++; console.log('  FAIL  ' + name); } };
const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
const thrown = (run) => { try { run(); return ''; } catch (e) { return e.message; } };

const tmp = mkdtempSync(join(tmpdir(), 'kit-programs-'));
const repo = join(tmp, 'kit');
const runtimeRoot = join(tmp, 'runtime');
mkdirSync(join(repo, 'scripts'), { recursive: true });
git(repo, 'init', '-q');
git(repo, 'config', 'user.email', 't@t');
git(repo, 'config', 'user.name', 't');
const commit = (text) => {
  writeFileSync(join(repo, 'scripts', 'lib.mjs'), `export const v = '${text}';\n`);
  git(repo, 'add', '.');
  git(repo, 'commit', '-qm', text);
  return git(repo, 'rev-parse', '--short', 'HEAD');
};

const builds = [];
const build = (left) => (tree) => {
  builds.push(tree);
  mkdirSync(join(tree, 'bin'), { recursive: true });
  for (const file of requiredPrograms(tree).filter((name) => !left.some((out) => name.startsWith(out)))) writeFileSync(join(tree, 'bin', file), 'program');
};
const publish = (made = build([]), extra = {}) => publishRuntime({ repo, runtimeRoot, graceHours: 0, lines: [], build: made, ...extra });
const current = () => basename(currentRuntime(runtimeRoot));

const plain = commit('no rust');
publish();
ok('a tree with no Rust workspace builds no program and publishes', current() === plain && requiredPrograms(join(runtimeRoot, plain)).length === 0);

mkdirSync(join(repo, 'rust'), { recursive: true });
writeFileSync(join(repo, 'rust', 'Cargo.toml'), '[workspace]\n');
const first = commit('rust');
publish();
const PROGRAMS = ['hook-service', 'kit-sync-data', 'kit-hook', 'kit-build', 'kit-q', 'kit.', 'kit-status-line'];
ok('the copy holds the service and, beside it, the sync worker, the program of Codex, the build runner, the search, the commands and the status line', current() === first
  && PROGRAMS.every((name) => requiredPrograms(join(runtimeRoot, first)).some((file) => file.startsWith(name)))
  && missingPrograms(join(runtimeRoot, first)).length === 0);
ok('the copy left is recorded', previousRuntime(runtimeRoot) === plain);

const second = commit('two');
for (const left of PROGRAMS) {
  const why = thrown(() => publish(build([left])));
  ok(`a build without ${left} publishes nothing`, why.includes(left) && current() === first && !existsSync(join(runtimeRoot, second)));
}
const failed = thrown(() => publish(() => { throw new Error('the compiler said no'); }));
ok('a failed build publishes nothing and leaves no staging folder', failed.includes('compiler') && current() === first
  && !readdirSync(runtimeRoot).some((name) => name.startsWith('.staging-')));

publish();
const count = builds.length;
publish();
ok('a republish of a whole copy builds nothing', current() === second && builds.length === count);

rmSync(join(runtimeRoot, second, 'bin', requiredPrograms(join(runtimeRoot, second)).find((file) => file.startsWith('kit-sync-data'))));
goBack(runtimeRoot);
const why = thrown(() => publish(build(['kit-sync-data'])));
ok('an existing copy that lost a program is not made current without it', why.includes('kit-sync-data') && current() === first);
publish();
ok('an existing copy that lost a program gets it back', current() === second && missingPrograms(join(runtimeRoot, second)).length === 0);

goBack(runtimeRoot);
ok('one step goes back', current() === first && previousRuntime(runtimeRoot) === second);
goBack(runtimeRoot);
ok('a second step comes forward', current() === second && previousRuntime(runtimeRoot) === first);
goBack(runtimeRoot);
const LONG_AGO = new Date(Date.now() - 24 * 60 * 60 * 1000);
utimesSync(join(runtimeRoot, first), LONG_AGO, LONG_AGO);
commit('three');
publish(build([]), { keep: 2 });
ok('the copy current left survives the prune, the oldest though it is', previousRuntime(runtimeRoot) === first
  && existsSync(join(runtimeRoot, first)) && !existsSync(join(runtimeRoot, plain)));

rmSync(join(runtimeRoot, first), { recursive: true, force: true });
const gone = currentRuntime(runtimeRoot);
ok('with no earlier copy, going back throws and current stays', thrown(() => goBack(runtimeRoot)).includes('no earlier') && currentRuntime(runtimeRoot) === gone);

const script = fileURLToPath(new URL('./runtime-publish.mjs', import.meta.url));
const byHand = spawnSync(process.execPath, [script, '--back', '--runtime', runtimeRoot], { encoding: 'utf8', env: { ...process.env, npm_lifecycle_event: '' } });
ok('going back is refused outside its npm script', byHand.status === 1 && /publish:back/.test(byHand.stderr) && currentRuntime(runtimeRoot) === realpathSync(gone));

// An export whose hooks.json lets a tool call pass unjudged, or names a file it does not hold, is not published.
const put = (path, text) => {
  mkdirSync(join(repo, path, '..'), { recursive: true });
  writeFileSync(join(repo, path), text);
};
const RUN = 'node "${CLAUDE_PLUGIN_ROOT}/hooks/compat-run.mjs" gate.mjs';
const SERVE = '"${CLAUDE_PLUGIN_ROOT}/bin/hook-service" --start';
const CLIENT = '${CLAUDE_PLUGIN_ROOT}/bin/kit-hook';
const wire = (onFailure, modules) => put('hooks/hooks.json', JSON.stringify({ modules, hooks: {
  SessionStart: [{ hooks: [{ command: RUN }, { command: SERVE }] }],
  PreToolUse: [{ hooks: [{ command: CLIENT, args: ['claude', 'PreToolUse'], onFailure }] }],
} }));
for (const path of ['hooks/compat-run.mjs', 'hooks/gate.mjs']) put(path, '\n');
const before = current();
const refused = (text, ...named) => {
  const sha = commit(text);
  const why = thrown(() => publish());
  return current() === before && !existsSync(join(runtimeRoot, sha)) && named.every((part) => why.includes(part));
};
wire(undefined);
ok('an export whose failed check would let a call pass is not published', refused('passes', 'refuses the call when it fails'));
wire(undefined, ['./service-module/module.js']);
ok('an export whose wiring names a module it does not hold is not published', refused('module gone', 'names hooks/service-module/module.js'));
wire('block');
rmSync(join(repo, 'hooks', 'gate.mjs'));
ok('an export missing a script its wiring names is not published', refused('script gone', 'hooks/gate.mjs'));
put('hooks/gate.mjs', '\n');
ok('a named program the build left out is not published', thrown(() => publish(build(['hook-service']))).includes('hook-service') && current() === before);
const wired = commit('wired');
publish();
ok('a wired export that names a built program is published', current() === wired);

const HELD_BY_THE_KIT = readFileSync(join(import.meta.dirname, '..', 'rust', 'crates', 'hook-service', 'wiring', 'claude-http.json'), 'utf8');
const ofTheDoor = (change = (wiring) => wiring) => put('hooks/hooks.json', JSON.stringify(change(JSON.parse(HELD_BY_THE_KIT))));
ofTheDoor((wiring) => { delete wiring.hooks.PreToolUse[0].hooks[0].onFailure; return wiring; });
commit('door passes');
ok('an export whose door would let a call pass when it is gone is not published', thrown(() => publish()).includes('refuses the call when it fails') && current() === wired);
ofTheDoor();
const door = commit('door');
publish();
ok('an export wired to the door is published', current() === door);

const broken = join(tmp, 'broken');
mkdirSync(join(broken, 'rust'), { recursive: true });
writeFileSync(join(broken, 'rust', 'Cargo.toml'), '[workspace]\nmembers = []\n');
ok('a cargo build that fails throws and copies nothing', /release build/.test(thrown(() => buildPrograms(broken, { targetDir: join(tmp, 'target') })))
  && !existsSync(join(broken, 'bin')));

rmSync(tmp, { recursive: true, force: true });
console.log(`\npublish-programs: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
