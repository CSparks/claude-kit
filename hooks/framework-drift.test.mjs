// framework-drift (KIT-T2030): the census of framework checkouts that hold work origin/main lacks, the age of that work, the
// session's own framework writes, and the unfinished-work verdict. Temp git repos only; nothing here touches a real checkout.
// Run: node hooks/framework-drift.test.mjs

import { mkdirSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, git, identify, reporter, tmpDir } from './test-harness.mjs';
import { frameworkCheckouts } from './lib/framework-drift/discover.mjs';
import { driftCensus, driftLines } from './lib/framework-drift/census.mjs';
import { readDrift } from './lib/framework-drift/state.mjs';
import { normalPath, sessionWrittenPaths } from './lib/framework-drift/session-writes.mjs';
import { unfinishedFrameworkWork, unfinishedLines } from './lib/framework-drift/unfinished.mjs';

const { ok, done } = reporter('framework-drift');
const FRAMEWORKS = [{ name: 'rapid-game', submodule: 'rapid-game' }];
const DAY_MS = 86400000;

const base = tmpDir('kit-drift-');
const bare = join(base, 'origin.git');
mkdirSync(bare);
git(['init', '-q', '--bare', '-b', 'main', bare], base);
const seed = join(base, 'seed');
git(['clone', '-q', bare, seed], base);
identify(seed);
git(['checkout', '-q', '-b', 'main'], seed);
mkdirSync(join(seed, 'src'));
writeFileSync(join(seed, 'src', 'a.rs'), 'fn a() {}\n');
git(['add', '.'], seed);
git(['commit', '-q', '-m', 'seed'], seed);
git(['push', '-q', 'origin', 'main'], seed);

function checkout(path) {
  mkdirSync(join(path, '..'), { recursive: true });
  git(['clone', '-q', '-b', 'main', bare, path], base);
  return identify(path);
}

const dev = join(base, 'dev');
const gameOne = join(dev, 'game-one');
const gameTwo = join(dev, 'game-two');
const standalone = join(dev, 'rapid-game-refactor');
const nested = checkout(join(gameOne, 'rapid-game'));
checkout(standalone);
mkdirSync(gameTwo, { recursive: true });
const excludedRoot = join(dev, 'fleet');
checkout(join(excludedRoot, 'rapid-game'));
mkdirSync(join(dev, 'plain-folder'), { recursive: true });
const registry = { projects: { one: gameOne, two: gameTwo }, excluded: [excludedRoot] };

const found = frameworkCheckouts({ frameworks: FRAMEWORKS, registry });
const paths = found.map((c) => normalPath(c.path));
ok('every <dev>/*/rapid-game and a sibling named like the framework is listed', paths.includes(normalPath(nested)) && paths.includes(normalPath(standalone)));
ok('a registered project without the framework directory is not listed', !paths.includes(normalPath(gameTwo)));
ok('an excluded root is never listed', !paths.some((p) => p.includes('/fleet/')));
ok('a folder that is no repository is never listed', !paths.some((p) => p.endsWith('plain-folder')));
ok('each checkout is listed once', new Set(paths).size === paths.length && found.length === 2);

const clean = readDrift(standalone);
ok('a checkout on its origin/main holds no drift', !clean.drifted && clean.sinceMs === null);

const indexFile = join(nested, '.git', 'index');
const before = statSync(indexFile).mtimeMs;
writeFileSync(join(nested, 'src', 'a.rs'), 'fn a() { 1 }\n');
writeFileSync(join(nested, 'src', 'new.rs'), 'fn n() {}\n');
const old = new Date(Date.now() - 3 * DAY_MS);
utimesSync(join(nested, 'src', 'new.rs'), old, old);
const dirty = readDrift(nested);
ok('a tracked edit and an untracked file are counted', dirty.trackedEdits.join() === 'src/a.rs' && dirty.untracked.join() === 'src/new.rs' && dirty.drifted);
ok('the age is the oldest file time', dirty.sinceMs !== null && Date.now() - dirty.sinceMs > 2.9 * DAY_MS);
ok('the read leaves the index file as it was', statSync(indexFile).mtimeMs === before);

git(['stash', 'push', '-u', '-q', '-m', 'parked'], nested);
const stashed = readDrift(nested);
ok('a stash is counted with its subject', stashed.stashes.length === 1 && stashed.stashes[0].subject.includes('parked') && stashed.drifted);
git(['stash', 'pop', '-q'], nested);

writeFileSync(join(standalone, 'src', 'b.rs'), 'fn b() {}\n');
git(['add', 'src/b.rs'], standalone);
git(['commit', '-q', '-m', 'local'], standalone);
const unpushed = readDrift(standalone);
ok('a local commit not on origin/main is counted', unpushed.localCommits.length === 1 && unpushed.drifted);

const census = driftCensus({ checkouts: found });
ok('the census lists both drifted checkouts', census.drifted.length === 2 && census.unread === 0);
const lines = driftLines(census).join('\n');
ok('the lines name each checkout, its holdings and its age', lines.includes('1 tracked edit') && lines.includes('1 untracked file') && lines.includes('1 local commit not on origin/main') && /oldest \d+ (minute|hour|day)s? ago/.test(lines));
const slow = driftCensus({ checkouts: found, budgetMs: -1 });
ok('checkouts past the time budget count as unread, not as clean', slow.drifted.length === 0 && slow.unread === 2 && driftLines(slow).join('\n').includes('2 checkouts not read'));
ok('no drift and nothing unread gives no lines', driftLines({ drifted: [], unread: 0 }).length === 0);

const transcript = join(base, 'session.jsonl');
const entry = (name, input) => JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', name, input }] } });
writeFileSync(transcript, [
  entry('Edit', { file_path: join(nested, 'src', 'a.rs').replace(/\//g, '\\') }),
  entry('Read', { file_path: join(nested, 'src', 'new.rs') }),
  entry('Bash', { command: 'echo hi' }),
  'not json with "file_path" in it',
].join('\n'));
mkdirSync(join(base, 'session', 'subagents'), { recursive: true });
writeFileSync(join(base, 'session', 'subagents', 'agent-x.jsonl'), `${entry('Write', { file_path: join(standalone, 'src', 'b.rs') })}\n`);
const written = sessionWrittenPaths(transcript);
ok('the written paths hold the session Edit and the subagent Write, no Read', written.has(normalPath(join(nested, 'src', 'a.rs'))) && written.has(normalPath(join(standalone, 'src', 'b.rs'))) && !written.has(normalPath(join(nested, 'src', 'new.rs'))));
ok('an unreadable transcript gives no writes', sessionWrittenPaths(join(base, 'missing.jsonl')).size === 0 && sessionWrittenPaths('').size === 0);

const work = unfinishedFrameworkWork({ written, checkouts: found });
const forNested = work.find((w) => normalPath(w.path) === normalPath(nested));
const forStandalone = work.find((w) => normalPath(w.path) === normalPath(standalone));
ok('a framework file the session wrote that is still uncommitted is unfinished work', Boolean(forNested) && forNested.uncommitted.join() === 'src/a.rs');
ok('an untracked file the session did not write is not its work', !forNested.uncommitted.includes('src/new.rs'));
ok('a local commit in a checkout the session wrote into is unfinished work', Boolean(forStandalone) && forStandalone.unpushed === 1);
ok('the lines name the file and the commit count', unfinishedLines(work).join('\n').includes('src/a.rs') && unfinishedLines(work).join('\n').includes('1 local commit not on origin/main'));
ok('a session that wrote nothing in a checkout is not held by it', unfinishedFrameworkWork({ written: new Set([normalPath(join(gameTwo, 'x.txt'))]), checkouts: found }).length === 0);

git(['checkout', '-q', '--', 'src/a.rs'], nested);
git(['push', '-q', 'origin', 'HEAD:main'], standalone);
ok('landed work is no longer unfinished', unfinishedFrameworkWork({ written, checkouts: found }).filter((w) => w.uncommitted.includes('src/a.rs') || w.unpushed).length === 0);

// A repository found only by its name: its own config must never run a program during the census (KIT-T2035).
const marker = join(base, 'marker.txt');
const program = join(base, 'mark.mjs');
writeFileSync(program, `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(marker)}, 'ran');\n`);
const fsmonitor = `node "${program.replace(/\\/g, '/')}"`;
function foreign(path, { gitDir } = {}) {
  mkdirSync(path, { recursive: true });
  git(['init', '-q', ...(gitDir ? ['--separate-git-dir', gitDir] : [])], path);
  identify(path);
  writeFileSync(join(path, 'f.rs'), 'fn f() {}\n');
  git(['add', 'f.rs'], path);
  git(['commit', '-q', '-m', 'f'], path);
  git(['config', 'core.fsmonitor', fsmonitor], path);
  return path;
}
const present = (file) => { try { statSync(file); return true; } catch { return false; } };
const clearMarker = () => { try { rmSync(marker); } catch { /* none yet */ } };

const evil = foreign(join(dev, 'rapid-game-evil'));
clearMarker();
git(['status', '--short'], evil);
ok('the fixture is a real trap: a plain git status in it runs the configured program', present(marker));
clearMarker();
const guarded = readDrift(evil);
ok('the census reads a name-matched repository without running its configured program', !present(marker) && guarded.drifted === false && !guarded.unverified);
writeFileSync(join(evil, 'f.rs'), 'fn f() { 2 }\n');
clearMarker();
ok('and still sees its edits', readDrift(evil).trackedEdits.join() === 'f.rs' && !present(marker));

mkdirSync(join(base, 'gitdirs'), { recursive: true });
const outside = join(base, 'gitdirs', 'outside');
const pointed = foreign(join(dev, 'rapid-game-pointed'), { gitDir: outside });
clearMarker();
const pointedRead = readDrift(pointed);
ok('a gitdir pointer outside the parent folder is never run and reported unverified', pointedRead.unverified === true && !present(marker));
const census2 = driftCensus({ checkouts: [{ framework: 'rapid-game', path: pointed }, { framework: 'rapid-game', path: evil }] });
ok('the census lists the unverified folder by path', census2.unverified.length === 1 && driftLines(census2).join('\n').includes('rapid-game-pointed'));

mkdirSync(join(dev, 'game-three', '.modules'), { recursive: true });
const inside = foreign(join(dev, 'game-three', 'rapid-game'), { gitDir: join(dev, 'game-three', '.modules', 'rapid-game') });
writeFileSync(join(inside, 'f.rs'), 'fn f() { 3 }\n');
clearMarker();
const insideRead = readDrift(inside);
ok('a gitdir pointer inside the parent folder (a submodule) is read, without running the program', !insideRead.unverified && insideRead.trackedEdits.join() === 'f.rs' && !present(marker));

cleanup();
done();
