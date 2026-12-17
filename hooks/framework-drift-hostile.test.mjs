// framework-drift-hostile (KIT-T2035, KIT-T2036, KIT-T2037): git runs only in a registered framework checkout. A folder found only
// by its name beside the registered projects is listed "not read" and never run, whatever its config holds; a registered checkout
// is run with the fsmonitor and hooks switched off, submodules ignored and git stopped at its parent. Temp repos and marker files only.
// Run: node hooks/framework-drift-hostile.test.mjs

import { mkdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, git, identify, reporter, tmpDir } from './test-harness.mjs';
import { driftCensus, driftLines } from './lib/framework-drift/census.mjs';
import { frameworkCheckouts } from './lib/framework-drift/discover.mjs';
import { readDrift } from './lib/framework-drift/state.mjs';
import { unfinishedFrameworkWork } from './lib/framework-drift/unfinished.mjs';

const { ok, done } = reporter('framework-drift-hostile');

const base = tmpDir('kit-drift-hostile-');
const dev = join(base, 'dev');
const marker = join(base, 'marker.txt');
const program = join(base, 'mark.mjs');
writeFileSync(program, `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(marker)}, 'ran'); process.stdin.pipe(process.stdout);\n`);
const command = `node "${program.replace(/\\/g, '/')}"`;
const present = () => { try { statSync(marker); return true; } catch { return false; } };
const clearMarker = () => { try { rmSync(marker); } catch { /* none yet */ } };
const FRAMEWORKS = [{ name: 'rapid-game', submodule: 'rapid-game' }];

/** A repository with one committed file that names the `trap` filter and diff driver, then an edit; `config` is [key, value] pairs. */
function repo(path, config, { touchOnly = false } = {}) {
  mkdirSync(path, { recursive: true });
  git(['init', '-q'], path);
  identify(path);
  writeFileSync(join(path, '.gitattributes'), '*.rs filter=trap diff=trap\n');
  writeFileSync(join(path, 'f.rs'), 'fn f() {}\n');
  git(['add', '.'], path);
  git(['commit', '-q', '-m', 'f'], path);
  for (const [key, value] of config) git(['config', key, value], path);
  writeFileSync(join(path, 'f.rs'), touchOnly ? 'fn f() {}\n' : 'fn f() { 2 }\n');
  return path;
}
const entry = (path, registered) => ({ framework: 'rapid-game', path, registered });
const census = (...entries) => { clearMarker(); const result = driftCensus({ checkouts: entries }); return { result, ran: present() }; };

const TRAPS = {
  'a filter driver': [['filter.trap.clean', command], ['filter.trap.smudge', 'cat']],
  'a textconv driver': [['diff.trap.textconv', command]],
  'an fsmonitor': [['core.fsmonitor', command]],
  'a pager and an alias': [['core.pager', command], ['alias.st', `!${command}`]],
  'an include': [['include.path', join(base, 'extra.cfg').replace(/\\/g, '/')]],
};
writeFileSync(join(base, 'extra.cfg'), `[filter "trap"]\n\tclean = ${command}\n`);

const control = repo(join(dev, 'rapid-game-control'), TRAPS['a filter driver'], { touchOnly: true });
clearMarker();
git(['status', '--short'], control);
ok('the fixture is a real trap: a plain git status in it runs the filter driver', present());
const monitorControl = repo(join(dev, 'rapid-game-control-2'), TRAPS['an fsmonitor']);
clearMarker();
git(['status', '--short'], monitorControl);
ok('the fixture is a real trap: a plain git status in it runs the fsmonitor', present());

let n = 0;
for (const [name, config] of Object.entries(TRAPS)) {
  const sibling = repo(join(dev, `rapid-game-trap-${n++}`), config, { touchOnly: name === 'a filter driver' });
  const { result, ran } = census(entry(sibling, false));
  ok(`${name} in a folder found only by its name: git never runs, the folder is listed not read`, !ran && result.unregistered.length === 1 && result.drifted.length === 0);
  clearMarker();
  ok(`${name}: unfinished work there is not judged either`, unfinishedFrameworkWork({ written: new Set([`${sibling.replace(/\\/g, '/').toLowerCase()}/f.rs`]), checkouts: [entry(sibling, false)] }).length === 0 && !present());
}
const lines = driftLines(census(entry(join(dev, 'rapid-game-trap-0'), false)).result).join('\n');
ok('the lines name the unregistered folder and say it is not read', lines.includes('rapid-game-trap-0') && /not read \(not a registered checkout/.test(lines));

const registeredMonitor = repo(join(dev, 'proj-a', 'rapid-game'), TRAPS['an fsmonitor']);
const monitored = census(entry(registeredMonitor, true));
ok('a registered checkout with an fsmonitor is read without running it, and its edit is seen', !monitored.ran && monitored.result.drifted.length === 1 && monitored.result.drifted[0].trackedEdits.join() === 'f.rs');
const registeredHooks = repo(join(dev, 'proj-b', 'rapid-game'), [['core.hooksPath', join(base, 'hooks-dir').replace(/\\/g, '/')]]);
ok('a registered checkout is read and its edit seen', census(entry(registeredHooks, true)).result.drifted.length === 1);

process.env.GIT_DIR = join(base, 'not-a-repo');
process.env.GIT_WORK_TREE = join(base, 'not-a-tree');
const underHook = readDrift(registeredHooks);
delete process.env.GIT_DIR;
delete process.env.GIT_WORK_TREE;
ok('GIT_* variables of the calling process never redirect the read', underHook.trackedEdits.join() === 'f.rs');

const outer = repo(join(dev, 'proj-c'), []);
mkdirSync(join(outer, 'rapid-game', '.git'), { recursive: true });
ok('the fixture is a real trap: a plain git status in the empty .git folder reports the repository above', git(['status', '--short'], join(outer, 'rapid-game')).includes('f.rs'));
const fallback = readDrift(join(outer, 'rapid-game'));
ok('a checkout whose .git holds no repository never falls back to the repository above it', fallback.drifted === false && fallback.trackedEdits.length === 0);

mkdirSync(join(base, 'gitdirs'), { recursive: true });
const pointed = join(dev, 'proj-d', 'rapid-game');
mkdirSync(pointed, { recursive: true });
git(['init', '-q', '--separate-git-dir', join(base, 'gitdirs', 'outside')], pointed);
const pointedCensus = census(entry(pointed, true));
ok('a registered checkout whose gitdir pointer leaves its parent folder is listed unverified and never run', pointedCensus.result.unverified.length === 1 && !pointedCensus.ran);
mkdirSync(join(dev, 'proj-e', '.modules'), { recursive: true });
const inside = join(dev, 'proj-e', 'rapid-game');
mkdirSync(inside, { recursive: true });
git(['init', '-q', '--separate-git-dir', join(dev, 'proj-e', '.modules', 'rapid-game')], inside);
identify(inside);
writeFileSync(join(inside, 'g.rs'), 'fn g() {}\n');
ok('a gitdir pointer inside the parent folder (a submodule) is read', readDrift(inside).untracked.join() === 'g.rs');

const registry = { projects: { a: join(dev, 'proj-a'), b: join(dev, 'proj-b'), refactor: join(dev, 'rapid-game-refactor') }, excluded: [] };
const refactor = repo(join(dev, 'rapid-game-refactor'), []);
const found = frameworkCheckouts({ frameworks: FRAMEWORKS, registry });
const flag = (path) => found.find((c) => c.path.replace(/\\/g, '/') === path.replace(/\\/g, '/'))?.registered;
ok('the submodule folder of a registered project is registered', flag(registeredMonitor) === true && flag(registeredHooks) === true);
ok('a registered project named like the framework is registered', flag(refactor) === true);
ok('a folder beside the registered projects found only by its name is not registered', flag(join(dev, 'rapid-game-trap-0')) === false && flag(join(dev, 'rapid-game-control')) === false);
ok('so a census of what discovery found runs git only in the registered ones', (() => {
  const all = driftCensus({ checkouts: found });
  return all.unregistered.length >= 3 && all.drifted.every((d) => found.find((c) => c.path === d.path).registered);
})());

cleanup();
done();
