// framework-drift-hostile (KIT-T2035, KIT-T2036): the census runs git only where a repository's own config cannot name a program, so a
// repository found only by its name never runs a filter, textconv, fsmonitor, pager, alias or include. Temp repos and marker files only.
// Run: node hooks/framework-drift-hostile.test.mjs

import { mkdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, git, identify, reporter, tmpDir } from './test-harness.mjs';
import { driftCensus, driftLines } from './lib/framework-drift/census.mjs';
import { inertConfig } from './lib/framework-drift/repo-config-check.mjs';
import { safeGit } from './lib/framework-drift/safe-git.mjs';
import { readDrift } from './lib/framework-drift/state.mjs';

const { ok, done } = reporter('framework-drift-hostile');

const base = tmpDir('kit-drift-hostile-');
const dev = join(base, 'dev');
const marker = join(base, 'marker.txt');
const program = join(base, 'mark.mjs');
writeFileSync(program, `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(marker)}, 'ran'); process.stdin.pipe(process.stdout);\n`);
const command = `node "${program.replace(/\\/g, '/')}"`;
const present = () => { try { statSync(marker); return true; } catch { return false; } };
const clearMarker = () => { try { rmSync(marker); } catch { /* none yet */ } };

/** A repository with one committed file that names the `trap` filter and diff driver; `config` is [key, value] pairs set afterwards. */
function repo(name, config, { gitDir, touchOnly = false } = {}) {
  const path = join(dev, name);
  mkdirSync(path, { recursive: true });
  git(['init', '-q', ...(gitDir ? ['--separate-git-dir', gitDir] : [])], path);
  identify(path);
  writeFileSync(join(path, '.gitattributes'), '*.rs filter=trap diff=trap\n');
  writeFileSync(join(path, 'f.rs'), 'fn f() {}\n');
  git(['add', '.'], path);
  git(['commit', '-q', '-m', 'f'], path);
  for (const [key, value] of config) git(['config', key, value], path);
  writeFileSync(join(path, 'f.rs'), touchOnly ? 'fn f() {}\n' : 'fn f() { 2 }\n');
  return path;
}
const read = (path) => { clearMarker(); const drift = readDrift(path); return { drift, ran: present() }; };

const filter = repo('rapid-game-filter', [['filter.trap.clean', command], ['filter.trap.smudge', 'cat']], { touchOnly: true });
clearMarker();
git(['status', '--short'], filter);
ok('the fixture is a real trap: a plain git status in it runs the filter driver', present());
const filtered = read(filter);
ok('a filter driver in the repository config is never run and the folder is reported unverified', filtered.drift.unverified === true && !filtered.ran);

const textconv = repo('rapid-game-textconv', [['diff.trap.textconv', command]]);
const converted = read(textconv);
ok('a textconv driver is never run and the folder is reported unverified', converted.drift.unverified === true && !converted.ran);

const monitor = repo('rapid-game-monitor', [['core.fsmonitor', command]]);
clearMarker();
git(['status', '--short'], monitor);
ok('the fixture is a real trap: a plain git status in it runs the fsmonitor', present());
const monitored = read(monitor);
ok('an fsmonitor in the repository config is never run and the folder is reported unverified', monitored.drift.unverified === true && !monitored.ran);
clearMarker();
safeGit(['--no-optional-locks', '-C', monitor, 'status', '--porcelain=v2']);
ok('even if a caller skipped the check, safeGit turns the fsmonitor off', !present());

const pager = repo('rapid-game-pager', [['core.pager', command], ['alias.st', `!${command}`]]);
ok('a pager and an alias are refused too', read(pager).drift.unverified === true);
const sibling = join(base, 'extra.cfg');
writeFileSync(sibling, '[filter "trap"]\n\tclean = cat\n');
const included = repo('rapid-game-include', [['include.path', sibling.replace(/\\/g, '/')]]);
ok('an include is refused, whatever it pulls in', read(included).drift.unverified === true);

const plain = repo('rapid-game-plain', [['remote.origin.url', 'git@example.com:x/y.git'], ['branch.main.remote', 'origin'], ['core.hooksPath', '.githooks']]);
const plainRead = read(plain);
ok('a repository whose config holds only plain keys is read, and its edit seen', !plainRead.drift.unverified && plainRead.drift.trackedEdits.join() === 'f.rs' && !plainRead.ran);

mkdirSync(join(base, 'gitdirs'), { recursive: true });
const pointed = repo('rapid-game-pointed', [], { gitDir: join(base, 'gitdirs', 'outside') });
ok('a gitdir pointer outside the parent folder is never run and reported unverified', read(pointed).drift.unverified === true);
mkdirSync(join(dev, 'game-three', '.modules'), { recursive: true });
const inside = repo('game-three/rapid-game', [], { gitDir: join(dev, 'game-three', '.modules', 'rapid-game') });
const insideRead = read(inside);
ok('a gitdir pointer inside the parent folder (a submodule) is read', !insideRead.drift.unverified && insideRead.drift.trackedEdits.join() === 'f.rs');

const census = driftCensus({ checkouts: [filter, textconv, plain, pointed].map((path) => ({ framework: 'rapid-game', path })) });
const lines = driftLines(census).join('\n');
ok('the census lists each unverified folder by path and still reports the readable one', census.unverified.length === 3 && census.drifted.length === 1 && lines.includes('rapid-game-filter') && lines.includes('rapid-game-pointed'));

const INERT = [
  '[core]\n\trepositoryformatversion = 0\n\tfilemode = false\n\tworktree = ../../../rapid-game\n\thooksPath = .githooks\n[remote "origin"]\n\turl = git@github.com:x/y.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[branch "main"]\n\tremote = origin\n\tmerge = refs/heads/main\n',
  '# a comment\n\n[user]\n\tname = t\n\temail = t@t\n[core] bare = false\n',
  '',
];
const COMMAND_VALUED = [
  '[core]\n\tpager = less',
  '[core]\n\tfsmonitor = x',
  '[core]\n\tsshCommand = ssh -i key',
  '[core]\n\teditor = vim',
  '[alias]\n\tst = !sh',
  '[filter "lfs"]\n\tclean = git-lfs clean',
  '[diff "x"]\n\ttextconv = cat',
  '[diff]\n\texternal = prog',
  '[merge "x"]\n\tdriver = prog',
  '[include]\n\tpath = other',
  '[includeIf "gitdir:~/"]\n\tpath = other',
  '[submodule "a"]\n\tupdate = !prog',
  '[remote "origin"]\n\tvcs = prog',
  '[credential]\n\thelper = store',
  '[core]\n\tbare = false \\\n\tfsmonitor = x',
  '[core]\n\tnot a key line',
  'orphan = 1',
];
for (const text of INERT) ok(`plain config passes: ${JSON.stringify(text.slice(0, 40))}`, inertConfig(text));
for (const text of COMMAND_VALUED) ok(`config that can name a program is refused: ${JSON.stringify(text.slice(0, 40))}`, !inertConfig(text));

cleanup();
done();
