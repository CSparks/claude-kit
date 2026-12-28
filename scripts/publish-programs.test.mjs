#!/usr/bin/env node
// A published copy holds the Rust programs or is not published, and one step goes back (KIT-T2283). The build is a stand-in
// that writes files; a release build from an export is the publish itself.
// Run: node scripts/publish-programs.test.mjs

import { existsSync, mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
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
ok('the copy holds the service and, beside it, the sync worker, the program of Codex and the build runner', current() === first
  && ['hook-service', 'kit-sync-data', 'kit-hook', 'kit-build'].every((name) => requiredPrograms(join(runtimeRoot, first)).some((file) => file.startsWith(name)))
  && missingPrograms(join(runtimeRoot, first)).length === 0);
ok('the copy left is recorded', previousRuntime(runtimeRoot) === plain);

const second = commit('two');
for (const left of ['hook-service', 'kit-sync-data', 'kit-hook', 'kit-build']) {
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

// An export whose hooks.json does not load the module, or names a file it does not hold, is not published.
const put = (path, text) => {
  mkdirSync(join(repo, path, '..'), { recursive: true });
  writeFileSync(join(repo, path), text);
};
const RUN = 'node "${CLAUDE_PLUGIN_ROOT}/hooks/compat-run.mjs" gate.mjs';
const LOADED = 'node "${CLAUDE_PLUGIN_ROOT}/hooks/service-module/loaded.mjs"';
const SERVE = '"${CLAUDE_PLUGIN_ROOT}/bin/hook-service" --start';
const wire = (modules) => put('hooks/hooks.json', JSON.stringify({ modules, hooks: { SessionStart: [{ hooks: [{ command: RUN }, { command: LOADED }, { command: SERVE }] }] } }));
for (const path of ['hooks/compat-run.mjs', 'hooks/gate.mjs', 'hooks/service-module/module.js', 'hooks/service-module/loaded.mjs']) put(path, '\n');
const before = current();
const refused = (text, ...named) => {
  const sha = commit(text);
  const why = thrown(() => publish());
  return current() === before && !existsSync(join(runtimeRoot, sha)) && named.every((part) => why.includes(part));
};
wire(undefined);
ok('an export whose wiring lacks the module entry is not published', refused('no entry', 'does not load'));
wire(['./service-module/module.js']);
rmSync(join(repo, 'hooks', 'gate.mjs'));
rmSync(join(repo, 'hooks', 'service-module', 'loaded.mjs'));
ok('an export missing a script its wiring names is not published', refused('scripts gone', 'hooks/gate.mjs', 'hooks/service-module/loaded.mjs'));
put('hooks/gate.mjs', '\n');
put('hooks/service-module/loaded.mjs', '\n');
rmSync(join(repo, 'hooks', 'service-module', 'module.js'));
ok('an export whose wiring names a module it does not hold is not published', refused('module gone', 'hooks/service-module/module.js'));
put('hooks/service-module/module.js', '\n');
ok('a named program the build left out is not published', thrown(() => publish(build(['hook-service']))).includes('hook-service') && current() === before);
const wired = commit('wired');
publish();
ok('a wired export that names a built program is published', current() === wired);

const broken = join(tmp, 'broken');
mkdirSync(join(broken, 'rust'), { recursive: true });
writeFileSync(join(broken, 'rust', 'Cargo.toml'), '[workspace]\nmembers = []\n');
ok('a cargo build that fails throws and copies nothing', /release build/.test(thrown(() => buildPrograms(broken, { targetDir: join(tmp, 'target') })))
  && !existsSync(join(broken, 'bin')));

rmSync(tmp, { recursive: true, force: true });
console.log(`\npublish-programs: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
