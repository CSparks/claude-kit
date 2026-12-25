// framework-drift (KIT-T2030): the census of framework checkouts that hold work origin/main lacks, the age of that work, the
// session's own framework writes, and the unfinished-work verdict. Temp git repos only; nothing here touches a real checkout.
// Run: node hooks/framework-drift.test.mjs

import { mkdirSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { cleanup, git, identify, reporter, submoduleOf, tmpDir } from '../test-harness.mjs';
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
const nested = submoduleOf(gameOne, bare, 'rapid-game');
checkout(standalone);
mkdirSync(gameTwo, { recursive: true });
const excludedRoot = join(dev, 'fleet');
checkout(join(excludedRoot, 'rapid-game'));
mkdirSync(join(dev, 'plain-folder'), { recursive: true });
const registry = { projects: { one: gameOne, two: gameTwo, refactor: standalone }, excluded: [excludedRoot] };

const found = frameworkCheckouts({ frameworks: FRAMEWORKS, registry });
const paths = found.map((c) => normalPath(c.path));
ok('every <dev>/*/rapid-game and a sibling named like the framework is listed', paths.includes(normalPath(nested)) && paths.includes(normalPath(standalone)));
ok('a registered project without the framework directory is not listed', !paths.includes(normalPath(gameTwo)));
ok('an excluded root is never listed', !paths.some((p) => p.includes('/fleet/')));
ok('a folder that is no repository is never listed', !paths.some((p) => p.endsWith('plain-folder')));
ok('each checkout is listed once', new Set(paths).size === paths.length && found.length === 2);
const inTemp = join(tmpdir(), `kit-drift-intemp-${process.pid}`);
const strayBeside = checkout(join(tmpdir(), `kit-drift-stray-${process.pid}`, 'rapid-game'));
mkdirSync(inTemp, { recursive: true });
const tempFound = frameworkCheckouts({ frameworks: FRAMEWORKS, registry: { projects: { t: inTemp }, excluded: [] } }).map((c) => normalPath(c.path));
ok('a project registered in the system temp folder does not make its other folders framework checkouts (KIT-T2039)', !tempFound.includes(normalPath(strayBeside)));
rmSync(inTemp, { recursive: true, force: true });
rmSync(join(strayBeside, '..'), { recursive: true, force: true });

const clean = readDrift(standalone);
ok('a checkout on its origin/main holds no drift', !clean.drifted && clean.sinceMs === null);

const indexFile = join(git(['rev-parse', '--absolute-git-dir'], nested).trim(), 'index');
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

cleanup();
done();
