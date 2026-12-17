// orient-framework-drift (KIT-T2030): session-start orientation lists every framework checkout holding work origin/main lacks, with
// its age, and stays silent when every checkout is clean. Throwaway repos and a throwaway registry only.
// Run: node hooks/orient-framework-drift.test.mjs

import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { TMP_REG, cleanup, git, hook, identify, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('orient-framework-drift');
const START = { hook_event_name: 'SessionStart' };

const base = tmpDir('kit-orient-drift-');
const bare = join(base, 'origin.git');
mkdirSync(bare);
git(['init', '-q', '--bare', '-b', 'main', bare], base);
const seed = join(base, 'seed');
git(['clone', '-q', bare, seed], base);
identify(seed);
git(['checkout', '-q', '-b', 'main'], seed);
writeFileSync(join(seed, 'a.rs'), 'fn a() {}\n');
git(['add', '.'], seed);
git(['commit', '-q', '-m', 'seed'], seed);
git(['push', '-q', 'origin', 'main'], seed);

const game = join(base, 'dev', 'game');
const framework = join(game, 'rapid-game');
mkdirSync(game, { recursive: true });
git(['clone', '-q', '-b', 'main', bare, framework], base);
identify(framework);
writeFileSync(TMP_REG, JSON.stringify({ projects: { game }, excluded: [] }));
// Orientation records its own project in the registry, and the census scans the folders beside every registered project: the
// session's repo sits inside the fixture so only fixture folders are scanned.
const cwd = join(base, 'dev', 'session');
mkdirSync(join(cwd, '.ai'), { recursive: true });
git(['init', '-q'], cwd);

const freshCache = () => ({ CLAUDE_KIT_CACHE_DIR: tmpDir('kit-orient-cache-') });
const clean = hook('orient.mjs', START, cwd, freshCache()).out;
ok('clean framework checkouts add no drift block', !/--- FRAMEWORK DRIFT ---/.test(clean));

writeFileSync(join(framework, 'a.rs'), 'fn a() { 2 }\n');
writeFileSync(join(framework, 'b.rs'), 'fn b() {}\n');
git(['stash', 'push', '-q', '-m', 'parked'], framework);
writeFileSync(join(framework, 'c.rs'), 'fn c() {}\n');
const dirtyCache = freshCache();
const dirty = hook('orient.mjs', START, cwd, dirtyCache).out;
ok('a checkout with an untracked file and a stash is listed under the drift block', /--- FRAMEWORK DRIFT ---/.test(dirty) && dirty.includes('2 untracked files') && dirty.includes('1 stash'));
ok('the line names the checkout and the age of its oldest work', dirty.includes('/dev/game/rapid-game') && /oldest \d+ (minute|hour|day)s? ago/.test(dirty));
ok('the block says to reconcile onto the framework main and never set work aside', /reconcile each onto the framework's main, never set it aside/.test(dirty));

git(['stash', 'drop', '-q'], framework);
for (const file of ['b.rs', 'c.rs']) rmSync(join(framework, file));
const reused = hook('orient.mjs', START, cwd, dirtyCache).out;
const recounted = hook('orient.mjs', START, cwd, freshCache()).out;
ok('a census taken minutes ago is reused by the next session start', /--- FRAMEWORK DRIFT ---/.test(reused));
ok('without that census the same checkout now reads clean', !/--- FRAMEWORK DRIFT ---/.test(recounted));

cleanup();
done();
