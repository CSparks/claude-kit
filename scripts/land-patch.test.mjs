// land-patch.test.mjs — the land-patch verb (KIT-T2069): a backed-up patch lands only when its sha256 matches the backup manifest,
// only for the included paths, with conflicts printed whole and untracked files copied without overwriting. Run: node scripts/land-patch.test.mjs

import { existsSync, mkdirSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, git, reporter, repo, TMP_REG, tmpDir } from '../hooks/test-harness.mjs';
import { CHANGED, runVerb, scenario, TRACKED, UNTRACKED, writeManifest } from '../hooks/land-patch-fixture.mjs';
import { includeMatcher, parseLandPatchArgs } from './land-patch/args.mjs';
import { ageProblem, backupRoots } from './land-patch/manifest.mjs';

const HOUR_MS = 60 * 60 * 1000;
const HOURS_AHEAD = 3;
const FUTURE = new Date(Date.now() + HOURS_AHEAD * HOUR_MS);

process.env.CLAUDE_KIT_REGISTRY = TMP_REG;
process.env.CLAUDE_KIT_TURN_STATE = tmpDir('land-state-');
const { ok, done } = reporter('land-patch');

const text = (d, rel) => readFileSync(join(d, rel), 'utf8');
const untouched = (d, rels) => rels.every((rel) => text(d, rel) === TRACKED[rel]);
const status = (d) => git(['status', '--porcelain'], d).trim();

try {
  const all = (s) => ['--include', 'src/*', 'docs/*', '--untracked-from', s.untracked];

  const s1 = scenario();
  const landed = runVerb(s1.d, [s1.patch, ...all(s1)]);
  ok('a patch with a matching manifest entry lands every included path', landed.code === 0 && Object.keys(CHANGED).every((rel) => text(s1.d, rel) === CHANGED[rel]));
  ok('the untracked files the includes match are copied byte for byte', Object.entries(UNTRACKED).every(([rel, body]) => text(s1.d, rel) === body));
  ok('the summary counts the tracked paths and the copied files', /3 tracked path\(s\) applied \(clean\), 2 untracked file\(s\) copied/.test(landed.out));

  const s2 = scenario();
  const limited = runVerb(s2.d, [s2.patch, '--include', 'src/a.mjs']);
  ok('only the included path is applied: a hunk of another path is left alone', limited.code === 0 && text(s2.d, 'src/a.mjs') === CHANGED['src/a.mjs'] && untouched(s2.d, ['src/b.mjs', 'docs/c.md']));
  ok('the pattern form is the same match git apply makes: * crosses a slash, ? is one character', includeMatcher(['src/*']) ('src/x/y.rs') && includeMatcher(['src/?.mjs'])('src/a.mjs') && !includeMatcher(['src/?.mjs'])('src/ab.mjs'));
  ok('a folder with a trailing slash means everything below it', includeMatcher(parseLandPatchArgs(['p', '--include', 'src/']).includes)('src/deep/a.rs'));

  const s3 = scenario();
  writeFileSync(s3.patch, `${readFileSync(s3.patch, 'utf8')}\n`);
  const tampered = runVerb(s3.d, [s3.patch, '--include', 'src/*']);
  ok('a patch whose sha256 differs from the manifest is refused and nothing is written', tampered.code === 1 && /does not match the manifest/.test(tampered.err) && untouched(s3.d, ['src/a.mjs']) && status(s3.d) === '');

  const s4 = scenario();
  writeManifest(s4.unit, Object.keys(UNTRACKED).map((rel) => `untracked/${rel}`));
  const unlisted = runVerb(s4.d, [s4.patch, '--include', 'src/*']);
  ok('a patch with no manifest entry is refused', unlisted.code === 1 && /has no entry/.test(unlisted.err) && status(s4.d) === '');

  const s5 = scenario();
  const loose = join(tmpDir('land-loose-'), 'loose.patch');
  writeFileSync(loose, readFileSync(s5.patch));
  const noManifest = runVerb(s5.d, [loose, '--include', 'src/*']);
  ok('a patch in no backup folder (no manifest.txt above it) is refused', noManifest.code === 1 && /no manifest\.txt/.test(noManifest.err) && status(s5.d) === '');

  const s6 = scenario({ localEdit: true });
  const conflicted = runVerb(s6.d, [s6.patch, '--include', 'src/*', 'docs/*']);
  ok('a conflicting hunk is applied with markers, exits 1 and names the file', conflicted.code === 1 && conflicted.err.includes('src/a.mjs') && /<<<<<<<|=======/.test(text(s6.d, 'src/a.mjs')));
  ok('the files that merged cleanly beside the conflict are applied', text(s6.d, 'src/b.mjs') === CHANGED['src/b.mjs'] && text(s6.d, 'docs/c.md') === CHANGED['docs/c.md']);
  ok('the conflict is listed whole, one line per unmerged file', /1 conflict\(s\)/.test(conflicted.err));

  const s7 = scenario();
  writeFileSync(join(s7.d, 'src', 'new.mjs'), 'export const n = 999;\n');
  writeFileSync(join(s7.d, 'docs', 'new.md'), UNTRACKED['docs/new.md']);
  const existing = runVerb(s7.d, [s7.patch, '--include', 'src/*', 'docs/*', '--untracked-from', s7.untracked]);
  ok('an untracked file whose path holds other bytes is never overwritten and is listed as a conflict', existing.code === 1 && text(s7.d, 'src/new.mjs') === 'export const n = 999;\n' && existing.err.includes('src/new.mjs'));
  ok('an untracked file already there with the same bytes is counted, not a conflict', /1 already there/.test(existing.out) && !existing.err.includes('docs/new.md'));

  const s8 = scenario();
  const narrow = runVerb(s8.d, [s8.patch, '--include', 'src/*', '--untracked-from', s8.untracked]);
  ok('an untracked file no include matches is not copied', narrow.code === 0 && existsSync(join(s8.d, 'src', 'new.mjs')) && !existsSync(join(s8.d, 'docs', 'new.md')));

  const s9 = scenario();
  writeManifest(s9.unit, ['tracked.patch', 'untracked/src/new.mjs']);
  const unlistedFile = runVerb(s9.d, [s9.patch, '--include', 'src/*', 'docs/*', '--untracked-from', s9.untracked]);
  ok('an untracked file with no manifest entry refuses the whole run before the patch applies', unlistedFile.code === 1 && /docs\/new\.md has no entry|untracked\/docs\/new\.md has no entry/.test(unlistedFile.err) && untouched(s9.d, ['src/a.mjs']) && !existsSync(join(s9.d, 'src', 'new.mjs')));

  const s10 = scenario();
  writeFileSync(join(s10.untracked, 'src', 'new.mjs'), 'export const n = 2;\n');
  const changedFile = runVerb(s10.d, [s10.patch, '--include', 'src/*', '--untracked-from', s10.untracked]);
  ok('an untracked file whose bytes differ from the manifest is refused', changedFile.code === 1 && /does not match the manifest/.test(changedFile.err) && untouched(s10.d, ['src/a.mjs']));

  const s11 = scenario();
  const dry = runVerb(s11.d, [s11.patch, ...all(s11), '--dry-run']);
  ok('a dry run checks the manifest, prints the plan and writes nothing', dry.code === 0 && /dry run/.test(dry.out) && status(s11.d) === '');

  const s12 = scenario();
  git(['checkout', '-q', '-b', 'side'], s12.d);
  ok('a checkout not on main is refused', /not main/.test(runVerb(s12.d, [s12.patch, '--include', 'src/*']).err) && status(s12.d) === '');

  const bare = repo();
  ok('a checkout the kit has not adopted is refused', /not a checkout the kit has adopted/.test(runVerb(bare, [scenario().patch, '--include', 'src/*']).err));

  const s13 = scenario();
  ok('an include that matches nothing is refused', /matches/.test(runVerb(s13.d, [s13.patch, '--include', 'nothing/*']).err) && status(s13.d) === '');

  const s14 = scenario();
  const args = (...a) => { try { parseLandPatchArgs(a); return ''; } catch (e) { return e.message; } };
  ok('a call with no --include is refused: nothing lands by default', /no --include/.test(args('p')));
  ok('an include that climbs, is absolute, starts with - or is a class is refused', ['../x', '/etc/x', 'C:/x', '-x', 'src/[a]'].every((bad) => args('p', '--include', bad) !== ''));
  ok('an unknown option is refused', /unknown option --force/.test(args('p', '--include', 'a', '--force')));
  ok('a protected path (the .ai store) is refused even when an include names it', (() => {
    const patch = join(s14.unit, 'protected.patch');
    writeFileSync(patch, 'diff --git a/.ai/x.md b/.ai/x.md\nnew file mode 100644\nindex 0000000..e69de29\n--- /dev/null\n+++ b/.ai/x.md\n@@ -0,0 +1 @@\n+x\n');
    writeManifest(s14.unit, ['tracked.patch', 'protected.patch']);
    const r = runVerb(s14.d, [patch, '--include', '.ai/*']);
    return r.code === 1 && /hook, config or settings/.test(r.err) && !existsSync(join(s14.d, '.ai', 'x.md'));
  })());

  const s15 = scenario();
  const quoted = join(s15.unit, 'quoted.patch');
  writeFileSync(quoted, 'diff --git "a/.ai/x.md" "b/.ai/x.md"\nnew file mode 100644\nindex 0000000..e69de29\n--- /dev/null\n+++ "b/.ai/x.md"\n@@ -0,0 +1 @@\n+x\n');
  writeManifest(s15.unit, ['tracked.patch', 'quoted.patch']);
  const viaGit = runVerb(s15.d, [quoted, '--include', '.ai/*']);
  ok('the paths judged are the ones git reads: a quoted header a hand parser skips still names the protected path', viaGit.code === 1 && /hook, config or settings/.test(viaGit.err) && !existsSync(join(s15.d, '.ai', 'x.md')));

  const s16 = scenario();
  const garbage = join(s16.unit, 'garbage.patch');
  writeFileSync(garbage, 'diff --git a/x b/x\n@@ nonsense\n');
  writeManifest(s16.unit, ['tracked.patch', 'garbage.patch']);
  ok('a patch git cannot read is refused', runVerb(s16.d, [garbage, '--include', 'x']).code === 1 && status(s16.d) === '');

  const s17 = scenario();
  const big = join(s17.unit, 'big.patch');
  writeFileSync(big, Buffer.alloc((1 << 26) + 1));
  writeManifest(s17.unit, ['tracked.patch', 'big.patch']);
  const oversized = runVerb(s17.d, [big, '--include', 'src/*']);
  ok('a patch over the size limit is refused, not truncated', oversized.code === 1 && /over the \d+ byte limit/.test(oversized.err));

  const s18 = scenario();
  const elsewhere = tmpDir('land-elsewhere-');
  const outside = runVerb(s18.d, [s18.patch, '--include', 'src/*'], { roots: [elsewhere] });
  ok('a manifest outside every kit-owned backup root vouches for nothing: a patch and manifest an agent wrote itself are refused', outside.code === 1 && /not under a kit-owned backup root/.test(outside.err) && status(s18.d) === '');
  ok('with no backup root recorded nothing lands', runVerb(s18.d, [s18.patch, '--include', 'src/*'], { roots: [] }).code === 1);
  const young = runVerb(s18.d, [s18.patch, '--include', 'src/*'], { now: Date.now() });
  ok('a manifest made within the hour (a running session\'s) vouches for nothing', young.code === 1 && /less than 60 minutes old/.test(young.err) && status(s18.d) === '');

  const s20 = scenario();
  utimesSync(s20.patch, FUTURE, FUTURE);
  const touchedPatch = runVerb(s20.d, [s20.patch, ...all(s20)]);
  ok('a patch whose modification time is recent is refused, though its creation time is old enough', touchedPatch.code === 1 && /tracked\.patch is less than 60 minutes old/.test(touchedPatch.err) && status(s20.d) === '');

  const s21 = scenario();
  utimesSync(join(s21.untracked, 'src', 'new.mjs'), FUTURE, FUTURE);
  const touchedFile = runVerb(s21.d, [s21.patch, ...all(s21)]);
  ok('an untracked file made or changed within the hour is refused and nothing is written', touchedFile.code === 1 && /new\.mjs is less than 60 minutes old/.test(touchedFile.err) && untouched(s21.d, ['src/a.mjs']) && !existsSync(join(s21.d, 'docs', 'new.md')));

  const s22 = scenario();
  utimesSync(join(s22.unit, 'manifest.txt'), FUTURE, FUTURE);
  ok('a manifest whose modification time is recent is refused', /manifest\.txt is less than 60 minutes old/.test(runVerb(s22.d, [s22.patch, ...all(s22)]).err));

  const created = Date.now() - 2 * HOUR_MS;
  const aged = { birthtimeMs: created, mtimeMs: created, ctimeMs: created };
  ok('a file with every time old enough passes the age check', ageProblem('f', aged, Date.now()) === '');
  ok('the newest of creation, modification and change time sets the age', [{ mtimeMs: Date.now() }, { ctimeMs: Date.now() }].every((recent) => /less than 60 minutes/.test(ageProblem('f', { ...aged, ...recent }, Date.now()))));
  ok('a file system that records no creation time vouches for nothing', /no creation time/.test(ageProblem('f', { ...aged, birthtimeMs: 0 }, Date.now())));

  const evil = tmpDir('land-evil-');
  mkdirSync(join(evil, '.claude'), { recursive: true });
  writeFileSync(join(evil, '.claude', 'claude-kit-projects.json'), JSON.stringify({ backupRoots: [evil] }));
  const saved = { HOME: process.env.HOME, USERPROFILE: process.env.USERPROFILE };
  Object.assign(process.env, { HOME: evil, USERPROFILE: evil });
  const underEnvironment = backupRoots();
  Object.entries(saved).forEach(([name, value]) => { if (value === undefined) delete process.env[name]; else process.env[name] = value; });
  ok('the backup roots come from the account home: a HOME or USERPROFILE a caller sets redirects nothing', !underEnvironment.includes(evil));
  ok('the registry read is the one in the home it is given', backupRoots({ home: evil }).includes(evil));

  const s19 = scenario();
  process.env.GIT_DIR = join(tmpDir('land-gitdir-'), 'nope');
  process.env.GIT_INDEX_FILE = join(tmpDir('land-gitindex-'), 'idx');
  const redirected = runVerb(s19.d, [s19.patch, '--include', 'src/*']);
  ok('a git environment variable cannot redirect the verb: it is dropped, and the landing goes to the checkout', redirected.code === 0 && text(s19.d, 'src/a.mjs') === CHANGED['src/a.mjs'] && process.env.GIT_DIR === undefined);
} finally {
  cleanup();
}
done();
