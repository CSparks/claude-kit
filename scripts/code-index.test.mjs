#!/usr/bin/env node
// Tests for the code index (KIT-T101): symbol extraction per language, incremental refresh by
// mtime, kinds and the framework submodule, every q code/sym/file filter, prefilter soundness
// (it may only ADD candidates), and parity of the no-engine fallback.
// Run: node scripts/code-index.test.mjs

import { mkdirSync, mkdtempSync, readFileSync, rmSync, unlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, sep } from 'node:path';
import assert from 'node:assert/strict';
import { classify, extractSymbols } from './code-index-extract.mjs';
import { execFileSync } from 'node:child_process';
import { listIndexable, refreshIndex } from './code-index.mjs';
import { buildExtractor, buildMatcher, codeVerbRows, ftsCodeDefs, ftsDocLines, parseCodeArgs, prefilter } from './code-index-query.mjs';
import { resolveEngine } from './db-engine.mjs';

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const cache = mkdtempSync(join(tmpdir(), 'ci-cache-'));
process.env.CLAUDE_KIT_CODE_INDEX_DIR = cache;
const root = mkdtempSync(join(tmpdir(), 'ci-repo-'));
const put = (rel, text) => { mkdirSync(dirname(join(root, rel)), { recursive: true }); writeFileSync(join(root, rel), text); };
put('.gitmodules', '[submodule "rapid-game"]\n\tpath = rapid-game\n');
put('rapid-game/.git', 'gitdir: ../.git/modules/rapid-game\n');
put('rapid-game/.ai/config.yml', 'ids:\n  key: "RGT"\n');
put('rapid-game/.ai/tickets/RGT-T1-sleep.md', '---\nid: RGT-T1\ntitle: sleepwake rings\n---\nframework ticket body\n');
put('rapid-game/rust/core/src/lib.rs', 'pub trait Wake {}\npub fn frame_budget() {}\n');
put('.ai/config.yml', 'ids:\n  key: "GAM"\n');
put('.ai/tickets/GAM-T1-camps.md', '---\nid: GAM-T1\ntitle: puppet camps\n---\ngame ticket body\n');
put('.ai/decisions/GAM-D1.md', '---\nid: GAM-D1\ntitle: camps rule\n---\ndecision body\n');
put('package.json', '{}');
put('src/sim.rs', 'use std::collections::{HashMap, HashSet as Set};\npub use crate::wake::Wake;\n\npub mod camp;\nmod private;\n\n/// docs\npub struct Camp { x: u32 }\npub enum Mood { Calm }\npub trait Raid {}\nimpl Raid for Camp {}\nimpl Camp {\n    pub async fn spawn(&self) {}\n    pub(crate) const fn limit() -> u32 { 3 }\n}\nconst MAX_CAMPS: usize = 4;\nstatic mut COUNT: u32 = 0;\nmacro_rules! boom { () => {} }\ntype Alias = u32;\n');
put('shaders/terrain.wgsl', 'struct Light { dir: vec3<f32> }\n@group(0) @binding(0) var<uniform> light: Light;\nconst PI: f32 = 3.14;\nfn shade(p: vec3<f32>) -> f32 { return 1.0; }\n');
put('web/app.ts', 'export class Widget {}\nexport function render() {}\nexport const load = async () => 1;\nconst plain = 5;\nexport interface Props {}\n');
put('docs/guide.md', '# Guide\ntext about camps\n## Setup\n');
put('Cargo.lock', 'version = 4\n\n[[package]]\nname = "bevy_gltf"\nversion = "0.18.1"\n');
put('package-lock.json', '{"name":"locked_noise_pkg"}');
put('config/tuning.toml', '[camp]\nradius = 12\n[[wave]]\nsize = 3\n');

const readSrc = (rel) => readFileSync(join(root, rel), 'utf8');
const rows = (cmd, args) => codeVerbRows(cmd, args, root);
const locs = (r) => r.map((x) => x.loc).filter(Boolean);

await test('classify: kinds and languages; npm/yarn lockfiles and unknown types are not indexed, Cargo.lock is config', () => {
  assert.deepEqual(classify('a/b.rs'), { kind: 'code', lang: 'rust' });
  assert.deepEqual(classify('a/b.wgsl'), { kind: 'code', lang: 'wgsl' });
  assert.deepEqual(classify('d/x.md'), { kind: 'doc', lang: 'md' });
  assert.deepEqual(classify('c/x.toml'), { kind: 'config', lang: 'toml' });
  assert.deepEqual(classify('Cargo.lock'), { kind: 'config', lang: 'toml' });
  assert.deepEqual(classify('rapid-game/Cargo.lock'), { kind: 'config', lang: 'toml' });
  assert.equal(classify('package-lock.json'), null);
  assert.equal(classify('a/b.glb'), null);
});

await test('rust symbols: fn struct enum trait impl const static macro type mod use', () => {
  const syms = extractSymbols('rust', readSrc('src/sim.rs'));
  const has = (type, name) => syms.some((s) => s.type === type && s.name === name);
  for (const [t, n] of [['fn', 'spawn'], ['fn', 'limit'], ['struct', 'Camp'], ['enum', 'Mood'], ['trait', 'Raid'], ['const', 'MAX_CAMPS'], ['const', 'COUNT'], ['macro', 'boom'], ['type', 'Alias'], ['mod', 'camp'], ['mod', 'private'], ['use', 'HashMap'], ['use', 'Set'], ['use', 'Wake']]) assert.ok(has(t, n), `${t} ${n}`);
  const impls = syms.filter((s) => s.type === 'impl');
  assert.deepEqual(impls.map((s) => [s.name, s.scope]), [['Camp', 'Raid'], ['Camp', '']]);
});

await test('Cargo.lock: one package symbol per locked crate with its version; Cargo.toml [package] is a plain section', () => {
  const lock = [
    '# generated', 'version = 4', '', '[[package]]', 'name = "bevy_gltf"', 'version = "0.18.1"', 'source = "registry+x"',
    'dependencies = [', ' "gltf",', ']', '', '[[package]]', 'name = "gltf"', 'version = "1.4.1"', '',
  ].join('\n');
  assert.deepEqual(extractSymbols('toml', lock, 'Cargo.lock'), [
    { name: 'bevy_gltf', type: 'package', line: 5, scope: '0.18.1' },
    { name: 'gltf', type: 'package', line: 13, scope: '1.4.1' },
  ]);
  assert.deepEqual(extractSymbols('toml', '[package]\nname = "x"\nversion = "1"\n', 'crates/x/Cargo.toml').map((s) => s.type), ['section']);
});

await test('wgsl, js/ts, md and toml symbols', () => {
  const w = extractSymbols('wgsl', readSrc('shaders/terrain.wgsl'));
  assert.deepEqual(w.map((s) => `${s.type}:${s.name}`), ['struct:Light', 'var:light', 'const:PI', 'fn:shade']);
  const j = extractSymbols('js/ts', readSrc('web/app.ts'));
  assert.deepEqual(j.map((s) => `${s.type}:${s.name}`), ['class:Widget', 'fn:render', 'fn:load', 'const:plain', 'type:Props']);
  assert.deepEqual(extractSymbols('md', readSrc('docs/guide.md')).map((s) => s.name), ['Guide', 'Setup']);
  assert.deepEqual(extractSymbols('toml', readSrc('config/tuning.toml')).map((s) => s.name), ['camp', 'wave']);
});

await test('refresh indexes the repo and its framework submodule; second refresh is a no-op', async () => {
  const a = await refreshIndex(root);
  assert.ok(a.added > 8 && a.changed === 0 && a.removed === 0);
  a.handle?.close();
  const b = await refreshIndex(root);
  assert.equal(b.added + b.changed + b.removed, 0);
  b.handle?.close();
  assert.ok(a.files.some((f) => f.rel.startsWith('rapid-game/rust/')), 'framework source is indexed');
  assert.ok(a.files.some((f) => f.rel === 'rapid-game/.ai/tickets/RGT-T1-sleep.md' && f.kind === 'ticket'), 'framework tickets are indexed');
});

await test('q code and q sym answer a dependency pin from Cargo.lock; npm lockfiles stay out', async () => {
  assert.deepEqual(locs(await rows('code', ['name = "bevy_gltf"'])), ['Cargo.lock:4']);
  assert.deepEqual((await rows('sym', ['bevy_gltf', '--type', 'package'])).filter((r) => r.loc).map((r) => [r.loc, r.scope]), [['Cargo.lock:4', '0.18.1']]);
  assert.deepEqual(locs(await rows('code', ['locked_noise_pkg'])), [], 'package-lock.json is not indexed');
});

await test('refresh is incremental: a changed file, a new file and a removed file', async () => {
  put('src/new.rs', 'pub fn fresh_symbol() {}\n');
  put('src/sim.rs', readSrc('src/sim.rs') + 'pub fn appended() {}\n');
  const future = new Date(Date.now() + 5000);
  utimesSync(join(root, 'src/sim.rs'), future, future);
  put('src/gone.rs', 'fn bye() {}\n');
  let r = await refreshIndex(root); r.handle?.close();
  unlinkSync(join(root, 'src/gone.rs'));
  r = await refreshIndex(root); r.handle?.close();
  assert.equal(r.removed, 1);
  assert.deepEqual(locs(await rows('sym', ['fresh_symbol'])), ['src/new.rs:1']);
  assert.equal(locs(await rows('sym', ['appended'])).length, 1, 'the changed file was re-indexed');
  assert.deepEqual(locs(await rows('sym', ['bye'])), []);
});

await test('git change signal: warm refresh re-reads only what git reports (modify, add, delete, commit, checkout)', async () => {
  const g = mkdtempSync(join(tmpdir(), 'ci-git-'));
  const sh = (...a) => execFileSync('git', ['-C', g, '-c', 'user.email=t@t', '-c', 'user.name=t', ...a], { stdio: 'ignore' });
  const w = (rel, text) => { mkdirSync(dirname(join(g, rel)), { recursive: true }); writeFileSync(join(g, rel), text); };
  const db = join(cache, 'git-fixture.db');
  const refresh = async () => { const r = await refreshIndex(g, { dbPath: db }); r.handle?.close(); return r; };
  sh('init', '-q'); w('a.rs', 'fn one() {}\n'); w('b.rs', 'fn two() {}\n'); w('skip.log', 'x\n'); w('.gitignore', 'ignored.rs\n'); w('ignored.rs', 'fn hidden() {}\n');
  sh('add', '-A'); sh('commit', '-q', '-m', 'base');
  let r = await refresh();
  assert.equal(r.added, 2, 'tracked source only: gitignored files are not indexed');
  r = await refresh();
  assert.equal(r.added + r.changed + r.removed, 0, 'nothing moved, nothing re-read');
  w('a.rs', 'fn one() {}\nfn extra() {}\n'); w('c.rs', 'fn three() {}\n'); unlinkSync(join(g, 'b.rs'));
  r = await refresh();
  assert.deepEqual([r.added, r.changed, r.removed], [1, 1, 1]);
  sh('add', '-A'); sh('commit', '-q', '-m', 'work');
  r = await refresh();
  assert.equal(r.added + r.changed + r.removed, 0, 'committing what the index already holds changes nothing');
  sh('checkout', '-q', 'HEAD~1');
  r = await refresh();
  assert.deepEqual([r.added, r.changed, r.removed], [1, 1, 1], 'a HEAD move re-reads the files that differ (b.rs back, c.rs gone, a.rs reverted)');
  const warm = await refresh();
  const full = await refreshIndex(g, { dbPath: join(cache, 'git-full.db'), files: listIndexable(g) });
  full.handle?.close();
  assert.deepEqual(warm.files.map((f) => f.rel).sort(), full.files.map((f) => f.rel).sort(), 'warm file set equals a full listing');
  rmSync(g, { recursive: true, force: true });
});

await test('q sym: exact, fuzzy, --type, --lang, --path', async () => {
  assert.deepEqual(locs(await rows('sym', ['Camp', '--type', 'struct'])), ['src/sim.rs:8']);
  assert.equal(locs(await rows('sym', ['Camp'])).length, 3, 'struct + two impls');
  assert.ok((await rows('sym', ['amp', '--fuzzy'])).some((r) => r.name === 'Camp'));
  assert.deepEqual((await rows('sym', ['--type', 'trait', '--lang', 'rust'])).map((r) => r.name).sort(), ['Raid', 'Wake']);
  assert.deepEqual(locs(await rows('sym', ['--type', 'trait', '--path', 'rapid-game'])), ['rapid-game/rust/core/src/lib.rs:1']);
  assert.deepEqual((await rows('sym', ['--type', 'use', '--path', 'src'])).map((r) => r.name).sort(), ['HashMap', 'Set', 'Wake']);
  assert.deepEqual((await rows('sym', ['--type', 'mod'])).map((r) => r.name).sort(), ['camp', 'private']);
});

await test('q code: kind filter spans code, docs, config and tickets (framework included)', async () => {
  assert.ok(locs(await rows('code', ['camp', '--kind', 'doc'])).every((l) => l.startsWith('docs/')));
  assert.deepEqual(locs(await rows('code', ['radius', '--kind', 'config'])), ['config/tuning.toml:2']);
  const tickets = locs(await rows('code', ['ticket body', '--kind', 'ticket']));
  assert.deepEqual(tickets.sort(), ['.ai/tickets/GAM-T1-camps.md:5', 'rapid-game/.ai/tickets/RGT-T1-sleep.md:5']);
  assert.ok(!locs(await rows('code', ['ticket body'])).length, 'tickets are not searched unless asked');
});

await test('q code: -i, -w, --regex, --fuzzy, --lang, --path, -C, -l, -c, --limit', async () => {
  assert.equal(locs(await rows('code', ['camp', '--lang', 'rust', '-w'])).length > 0, true);
  assert.deepEqual(locs(await rows('code', ['CAMP_LIMIT', '-i', '--lang', 'rust'])), []);
  assert.ok(locs(await rows('code', ['max_camps', '-i', '--lang', 'rust'])).includes('src/sim.rs:16'));
  assert.deepEqual(locs(await rows('code', ['fn (spawn|limit)', '--regex', '--lang', 'rust'])).sort(), ['src/sim.rs:13', 'src/sim.rs:14']);
  assert.deepEqual(locs(await rows('code', ['spawn fn', '--fuzzy', '--lang', 'rust'])), ['src/sim.rs:13']);
  assert.deepEqual(locs(await rows('code', ['frame_budget', '--path', 'rapid-game'])), ['rapid-game/rust/core/src/lib.rs:2']);
  assert.deepEqual(locs(await rows('code', ['frame_budget', '--path', 'src'])), []);
  assert.deepEqual(locs(await rows('code', ['Light', '--lang', 'wgsl', '-A', '1'])).slice(0, 2), ['shaders/terrain.wgsl:1', 'shaders/terrain.wgsl-2']);
  assert.deepEqual((await rows('code', ['camp', '--lang', 'rust', '-l'])).map((r) => r.loc), ['src/sim.rs']);
  assert.match((await rows('code', ['camp', '--lang', 'rust', '-c']))[0].text, /^\d+$/);
  assert.deepEqual(await rows('code', ['(?<=async fn )\\w+', '--regex', '--lang', 'rust', '--path', 'src/sim.rs', '-o']), [{ loc: 'src/sim.rs:13', text: 'spawn' }], '-o prints the matched text only');
  assert.deepEqual((await rows('code', ['Wake', '--path', 'rapid-game', '-o'])).map((r) => r.text), ['Wake']);
  assert.deepEqual((await rows('code', ['Camp', '--path', 'src/sim.rs', '-w', '-o'])).map((r) => r.text), ['Camp', 'Camp', 'Camp'], '-o -w extracts whole-word hits (KIT-T1628)');
  assert.deepEqual((await rows('code', ['spawn async', '--path', 'src/sim.rs', '--fuzzy', '-o'])).map((r) => r.text), ['async', 'spawn'], '-o --fuzzy splits terms on whitespace (KIT-T1628)');
  const limited = await rows('code', ['camp', '--limit', '1', '--kind', 'code,doc,config']);
  assert.match(limited[limited.length - 1].text, /more hit\(s\).*--limit 0/);
});

await test('buildExtractor: -w keeps word boundaries, --fuzzy splits on whitespace, not the letter s (KIT-T1628)', () => {
  assert.deepEqual(buildExtractor('foo', { word: true })('a foo b foobar'), ['foo']);
  assert.deepEqual(buildExtractor('class list', { fuzzy: true })('the list of class names'), ['list', 'class']);
});

await test('definitions rank before plain mentions', async () => {
  const r = await rows('code', ['spawn', '--lang', 'rust']);
  assert.equal(r[0].loc, 'src/sim.rs:13');
});

await test('q file: substring, glob and filters', async () => {
  assert.deepEqual(locs(await rows('file', ['terrain'])), ['shaders/terrain.wgsl']);
  assert.deepEqual(locs(await rows('file', ['*.toml'])), ['config/tuning.toml']);
  assert.ok(locs(await rows('file', ['lib.rs', '--path', 'rapid-game'])).every((l) => l.startsWith('rapid-game/')));
});

await test('--not-path drops globs and directories from code, sym and file; repeatable', async () => {
  const all = locs(await rows('code', ['camp', '--lang', 'rust']));
  assert.ok(all.some((l) => l.startsWith('src/sim.rs')), 'baseline has src/sim.rs hits');
  assert.deepEqual(locs(await rows('code', ['camp', '--lang', 'rust', '--not-path', 'src'])), all.filter((l) => !l.startsWith('src/')), 'a plain directory drops its subtree');
  assert.deepEqual(locs(await rows('code', ['camp', '--lang', 'rust', '--not-path', '**/sim.rs'])), all.filter((l) => !l.startsWith('src/sim.rs')), 'a glob drops matching paths');
  assert.deepEqual(locs(await rows('code', ['camp', '--lang', 'rust', '--not-path', 'sim.*'])), all.filter((l) => !l.startsWith('src/sim.rs')), 'a glob with no slash also matches the file name');
  assert.deepEqual(locs(await rows('code', ['camp', '--lang', 'rust', '--not-path=src'])), all.filter((l) => !l.startsWith('src/')), '--not-path=VALUE is the same flag');
  assert.deepEqual(locs(await rows('code', ['frame_budget', '--not-path', 'rapid-game', '--not-path', 'docs'])), [], 'repeated flags all apply');
  assert.ok(locs(await rows('code', ['frame_budget'])).length > 0, 'the excluded text exists without the flag');
  assert.deepEqual(locs(await rows('code', ['camp', '--lang', 'rust', '--not-path', 'nothing/**'])), all, 'a glob matching nothing changes nothing');
  assert.deepEqual(locs(await rows('sym', ['--type', 'trait', '--not-path', 'rapid-game'])).filter((l) => l.startsWith('rapid-game/')), [], 'sym honours --not-path');
  assert.ok((await rows('sym', ['--type', 'trait'])).length > (await rows('sym', ['--type', 'trait', '--not-path', 'rapid-game'])).length, 'sym baseline has more');
  assert.deepEqual(locs(await rows('file', ['*.toml', '--not-path', 'config'])), [], 'file honours --not-path');
  assert.deepEqual(locs(await rows('file', ['terrain', '--not-path', '*.wgsl'])), [], 'file honours a basename glob');
});

await test('--glob keeps only matching paths in code and sym; repeatable, -g and --include alias it, ! negates (KIT-T843)', async () => {
  const all = locs(await rows('code', ['camp']));
  const sim = all.filter((l) => l.startsWith('src/sim.rs'));
  assert.ok(sim.length && sim.length < all.length, 'baseline has src/sim.rs and other hits');
  assert.deepEqual(locs(await rows('code', ['camp', '--glob', 'sim.rs'])), sim, 'a basename glob keeps matching files');
  assert.deepEqual(locs(await rows('code', ['camp', '--glob', '**/sim.rs'])), sim, 'a path glob keeps matching files');
  assert.deepEqual(locs(await rows('code', ['camp', '--glob=*.rs', '--path', 'src'])), all.filter((l) => l.startsWith('src/')), '--glob=VALUE composes with --path');
  assert.deepEqual(locs(await rows('code', ['camp', '-g', '*.rs', '--include', '*.toml'])).sort(), all.filter((l) => /\.(rs|toml):/.test(l)).sort(), 'globs are alternatives; -g and --include alias --glob');
  assert.deepEqual(locs(await rows('code', ['camp', '--glob', '!sim.rs'])), all.filter((l) => !l.startsWith('src/sim.rs')), 'a leading ! drops the match');
  assert.deepEqual(locs(await rows('code', ['camp', '--glob', '*.nothing'])), [], 'a glob matching no file yields no hits');
  assert.equal(parseCodeArgs(['x', '--glob', '*.mjs']).flags.unknown.length, 0, '--glob is a known flag');
  assert.deepEqual((await rows('sym', ['--type', 'trait', '--glob', 'lib.rs'])).map((r) => r.name), ['Wake'], 'sym honours --glob');
});

await test('unknown flag is reported, not silently ignored', async () => {
  process.env.CLAUDE_KIT_BUG_STORE = 'off';
  const r = await rows('code', ['camp', '--bogus']);
  assert.match(r[0].text, /does not take --bogus/);
  assert.equal(parseCodeArgs(['x', '-3']).flags.unknown.length, 0);
});

await test('KIT-T1744: --head-limit is refused by naming --limit, and files no kit bug', async () => {
  process.env.CLAUDE_KIT_BUG_STORE = 'off';
  const [r] = await rows('code', ['camp', '--head-limit', '15']);
  assert.match(r.text, /does not take --head-limit\. .*--limit N/);
  assert.doesNotMatch(r.text, /Filed as/);
});

await test('a lone -- makes the next token search text, and flags after it still apply (KIT-T678)', () => {
  const dashed = parseCodeArgs(['--', '--capture', '--limit', '0']);
  assert.equal(dashed.text, '--capture');
  assert.equal(dashed.flags.limit, 0);
  assert.deepEqual(dashed.flags.unknown, []);
  assert.deepEqual(parseCodeArgs(['x', '--bogus']).flags.unknown, ['--bogus'], 'control: without -- an unknown flag is still reported');
});

await test('a dash-led token that is not flag-shaped is search text, so it files no gap (KIT-T923)', () => {
  const dashed = parseCodeArgs(['-INBOX-|inboxId|INBOX-', '--regex']);
  assert.equal(dashed.text.includes('inboxId'), true);
  assert.deepEqual(dashed.flags.unknown, []);
  assert.deepEqual(parseCodeArgs(['-a b']).flags.unknown, []);
  assert.deepEqual(parseCodeArgs(['x', '-foo']).flags.unknown, ['-foo'], 'control: a flag-shaped unknown token is still reported');
});

await test('the only search text, flag-shaped (a CSS variable), is the text and files no gap (KIT-T1605)', () => {
  const css = parseCodeArgs(['--color-text', '--path', 'src/styles']);
  assert.equal(css.text, '--color-text');
  assert.deepEqual(css.flags.unknown, []);
  assert.deepEqual(parseCodeArgs(['x', '--color-text']).flags.unknown, ['--color-text'], 'control: beside other text it is still an unknown flag');
  assert.deepEqual(parseCodeArgs(['--foo', '--bar']).flags.unknown, ['--foo', '--bar'], 'control: two unknown flags and no text stay unknown');
});

await test('the unknown-flag answer tells how to search for text that starts with a dash (KIT-T923)', async () => {
  process.env.CLAUDE_KIT_BUG_STORE = 'off';
  const [row] = await rows('code', ['camp', '-foo']);
  assert.match(row.text, /does not take -foo/);
  assert.match(row.text, /q code -- <text>/);
});

await test('grep-style attached options: -B1 / -A1 / -C2 and --lang=wgsl equal their spaced forms (KIT-T303)', async () => {
  process.env.CLAUDE_KIT_BUG_STORE = 'off';
  const spaced = await rows('code', ['shade', '-B', '1', '--lang', 'wgsl']);
  assert.deepEqual(await rows('code', ['shade', '-B1', '--lang=wgsl']), spaced);
  assert.deepEqual(locs(spaced), ['shaders/terrain.wgsl-3', 'shaders/terrain.wgsl:4']);
  assert.deepEqual(await rows('code', ['Light', '-A1', '--lang', 'wgsl']), await rows('code', ['Light', '-A', '1', '--lang', 'wgsl']));
  assert.deepEqual(parseCodeArgs(['x', '-C2']).flags, parseCodeArgs(['x', '-C', '2']).flags);
  assert.deepEqual(parseCodeArgs(['x', '-B2']).flags.unknown, []);
  assert.deepEqual(parseCodeArgs(['x', '-Bx']).flags.unknown, ['-Bx'], 'a non-numeric count is still unknown');
  assert.deepEqual(parseCodeArgs(['x', '--bogus=1']).flags.unknown, ['--bogus=1'], 'an unknown option is still reported');
});

await test('--regex reads grep\'s \\| as alternation when no bare | is present (KIT-T304)', async () => {
  assert.deepEqual(locs(await rows('code', ['Light\\|shade', '--regex', '--lang', 'wgsl'])), ['shaders/terrain.wgsl:1', 'shaders/terrain.wgsl:2', 'shaders/terrain.wgsl:4']);
  assert.deepEqual(await rows('code', ['Light\\|shade', '--regex', '--lang', 'wgsl', '-l']), await rows('code', ['Light|shade', '--regex', '--lang', 'wgsl', '-l']));
  assert.equal(parseCodeArgs(['a\\|b', '--regex']).text, 'a|b');
  assert.equal(parseCodeArgs(['a\\|b|c', '--regex']).text, 'a\\|b|c', 'a bare | keeps JS meaning');
  assert.equal(parseCodeArgs(['a\\|b']).text, 'a\\|b', 'literal text is untouched without --regex');
  const plain = await rows('code', ['Light\\|shade', '--lang', 'wgsl']);
  assert.match(plain[0].text, /no literal "Light\\\|shade"; matched as 2 alternatives/, 'the literal pipe text finds nothing, and the fallback says so');
});

await test('prefilter soundness: a matching line always satisfies the prefilter (random regexes)', () => {
  const pieces = ['ab', 'c?', '(x|y)', '[a-z]', '\\.', 'd*', 'e+', 'f{2}', 'gh', 'ij?', '\\d', '(kl|mn)', 'op'];
  const alphabet = 'abcdefghijklmnopxy. 0123';
  let seed = 7;
  const rnd = (n) => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed % n; };
  let checked = 0;
  for (let i = 0; i < 400; i++) {
    const parts = Array.from({ length: 1 + rnd(4) }, () => pieces[rnd(pieces.length)]);
    const pat = parts.join('') + (rnd(4) === 0 ? `|${pieces[rnd(pieces.length)]}${pieces[rnd(pieces.length)]}` : '');
    const flags = { regex: true };
    const m = buildMatcher(pat, flags);
    const pre = prefilter(pat, flags);
    if (!m) continue;
    for (let j = 0; j < 60; j++) {
      const line = Array.from({ length: 4 + rnd(14) }, () => alphabet[rnd(alphabet.length)]).join('');
      if (!m(line)) continue;
      checked++;
      if (!pre) continue;
      const low = line.toLowerCase();
      const ok = pre.mode === 'and' ? pre.terms.every((t) => low.includes(t.toLowerCase())) : pre.terms.some((t) => low.includes(t.toLowerCase()));
      assert.ok(ok, `pattern ${pat} matched "${line}" but prefilter ${JSON.stringify(pre)} rejects it`);
    }
  }
  assert.ok(checked > 200, `only ${checked} matching lines exercised`);
});

await test('no-engine fallback answers the same hits as the index', async () => {
  const { codeVerbRows: indexed } = await import('./code-index-query.mjs');
  const want = (await indexed('code', ['camp', '--lang', 'rust', '--limit', '0'], root)).map((r) => r.loc);
  const engine = await resolveEngine();
  assert.ok(want.length > 0 && engine, 'an engine is present for this comparison');
  process.env.CLAUDE_KIT_CODE_INDEX_FORCE_SCAN = '1';
  const got = (await indexed('code', ['camp', '--lang', 'rust', '--limit', '0'], root)).map((r) => r.loc);
  delete process.env.CLAUDE_KIT_CODE_INDEX_FORCE_SCAN;
  assert.deepEqual(got.sort(), want.sort());
});

// ---- ftsCodeDefs: the "also in code" section under q fts ----------------------
const deco = mkdtempSync(join(tmpdir(), 'ci-deco-'));
const putDeco = (rel, text) => { mkdirSync(dirname(join(deco, rel)), { recursive: true }); writeFileSync(join(deco, rel), text); };
putDeco('.ai/config.yml', 'ids:\n  key: "DCO"\n');
putDeco('.ai/tickets/DCO-T1-decor.md', '---\nid: DCO-T1\ntitle: photoshop-style layer decoration\n---\nroles and skinning\n');
putDeco('rust/paint/decor.rs', 'pub struct Bevel { depth: u32 }\npub fn apply_bevel_pass() {}\nfn unrelated() {}\nuse crate::Bevel as Edge;\nimpl Bevel {}\n');
putDeco('docs/notes.md', '# Bevel\n');

await test('ftsCodeDefs: a term no ticket words surfaces the code definition, exact name first', async () => {
  const defs = await ftsCodeDefs('procedural texture layer bevel', deco);
  assert.deepEqual(defs.map((d) => [d.loc, d.type, d.name]), [
    ['rust/paint/decor.rs:1', 'struct', 'Bevel'],
    ['rust/paint/decor.rs:2', 'fn', 'apply_bevel_pass'],
  ]);
});

await test('ftsCodeDefs: skips uses, impls and doc headings; operators and short terms are not terms', async () => {
  assert.deepEqual(await ftsCodeDefs('edge OR NOT an', deco), []);
  assert.equal((await ftsCodeDefs('bevel', deco)).some((d) => ['impl', 'use'].includes(d.type) || d.loc.startsWith('docs/')), false);
});

await test('ftsCodeDefs: at most five hits', async () => {
  putDeco('rust/many.rs', Array.from({ length: 9 }, (_, i) => `fn widget_${i}() {}`).join('\n'));
  assert.equal((await ftsCodeDefs('widget', deco)).length, 5);
});

await test('CLI: q fts prints an "also in code" section only when a term names a definition', () => {
  const env = { ...process.env, CLAUDE_KIT_CODE_INDEX_DIR: cache, CLAUDE_KIT_Q_SERVER: 'off', CLAUDE_KIT_BUG_STORE: 'off' };
  const fts = (term) => execFileSync(process.execPath, [join(import.meta.dirname, 'q.mjs'), '--no-db', '--root', deco, 'fts', term], { encoding: 'utf8', env });
  assert.match(fts('bevel'), /also in code \(q sym\):\n.*rust\/paint\/decor\.rs:1\s+struct\s+Bevel/);
  assert.doesNotMatch(fts('decoration'), /also in code/);
});

await test('--project searches that registered project checkout from any cwd (code, sym, file)', async () => {
  const other = mkdtempSync(join(tmpdir(), 'ci-other-'));
  mkdirSync(join(other, '.ai'), { recursive: true });
  writeFileSync(join(other, '.ai', 'config.yml'), 'ids:\n  key: "OTH"\n');
  mkdirSync(join(other, 'scripts'), { recursive: true });
  writeFileSync(join(other, 'scripts', 'deploy.mjs'), 'export function deployToDevice() {}\n');
  const reg = join(cache, 'registry.json');
  writeFileSync(reg, JSON.stringify({ projects: { 'other-proj': other } }));
  const prior = process.env.CLAUDE_KIT_REGISTRY;
  process.env.CLAUDE_KIT_REGISTRY = reg;
  try {
    assert.deepEqual(locs(await rows('code', ['deployToDevice'])), []);
    assert.deepEqual(locs(await rows('code', ['deployToDevice', '--project', 'other-proj'])), ['scripts/deploy.mjs:1']);
    assert.deepEqual(locs(await rows('code', ['--project=OTH', 'deployToDevice'])), ['scripts/deploy.mjs:1']);
    assert.deepEqual(locs(await rows('sym', ['deployToDevice', '--project', 'other-proj'])), ['scripts/deploy.mjs:1']);
    assert.deepEqual(locs(await rows('file', ['deploy', '--project', 'other-proj'])), ['scripts/deploy.mjs']);
    await assert.rejects(rows('code', ['x', '--project', 'nope']), /unknown project 'nope'/);
    const env = { ...process.env, CLAUDE_KIT_CODE_INDEX_DIR: cache, CLAUDE_KIT_Q_SERVER: 'off', CLAUDE_KIT_REGISTRY: reg };
    const out = execFileSync(process.execPath, [join(import.meta.dirname, 'q.mjs'), '--root', root, 'code', 'deployToDevice', '--project', 'other-proj'], { encoding: 'utf8', env });
    assert.match(out, /scripts\/deploy\.mjs:1/);
  } finally {
    if (prior === undefined) delete process.env.CLAUDE_KIT_REGISTRY; else process.env.CLAUDE_KIT_REGISTRY = prior;
    rmSync(other, { recursive: true, force: true });
  }
});

await test('a framework submodule without a work store is indexed whole, whatever its crate folders are called', async () => {
  const g = mkdtempSync(join(tmpdir(), 'ci-fw-'));
  const w = (rel, text) => { mkdirSync(dirname(join(g, rel)), { recursive: true }); writeFileSync(join(g, rel), text); };
  const db = join(cache, 'fw-fixture.db');
  w('.gitmodules', '[submodule "rapid-game"]\n\tpath = rapid-game\n');
  w('rapid-game/rust/engine/rg-a/src/lib.rs', 'pub struct PendingUploads;\n');
  w('rapid-game/crates/rg-b/src/lib.rs', 'pub fn derive_paths_fixture() {}\n');
  w('src/main.rs', 'fn main() {}\n');
  const refresh = async () => { const r = await refreshIndex(g, { dbPath: db }); r.handle?.close(); return r; };
  const hit = async (sym) => (await codeVerbRows('code', [sym], g, (r, o) => refreshIndex(r, { ...o, dbPath: db }))).map((r) => r.loc);
  try {
    execFileSync('git', ['-C', g, 'init', '-q']);
    execFileSync('git', ['-C', join(g, 'rapid-game'), 'init', '-q']);
    const r = await refresh();
    assert.ok(r.files.some((f) => f.rel === 'rapid-game/rust/engine/rg-a/src/lib.rs'), 'crate under rust/ indexed');
    assert.ok(r.files.some((f) => f.rel === 'rapid-game/crates/rg-b/src/lib.rs'), 'crate under crates/ indexed');
    assert.deepEqual(await hit('PendingUploads'), ['rapid-game/rust/engine/rg-a/src/lib.rs:1']);
    assert.deepEqual(await hit('derive_paths_fixture'), ['rapid-game/crates/rg-b/src/lib.rs:1']);
    w('rapid-game/rust/engine/rg-a/src/extra.rs', 'pub fn warm_added() {}\n');
    await refresh();
    assert.deepEqual(await hit('warm_added'), ['rapid-game/rust/engine/rg-a/src/extra.rs:1'], 'warm refresh sees framework edits');
  } finally { rmSync(g, { recursive: true, force: true }); }
});

// KIT-T311 / KIT-T324: the greps that followed an empty q, with the terms they logged.
await test('q code answers a grep-style pattern, a --lang list, an absolute --path, .ai/config.yml, and says why it found nothing', async () => {
  const g = mkdtempSync(join(tmpdir(), 'ci-gap-'));
  const w = (rel, text) => { mkdirSync(dirname(join(g, rel)), { recursive: true }); writeFileSync(join(g, rel), text); };
  w('src/held.rs', 'sim.held.push(Held { id: 1 });\nuse rg_screens::in_play;\nlet name = "rg-screens";\n');
  w('docs/CLAUDE.md', '# SELF-COMMENTING CODE\nA comment says what the block does.\n');
  w('docs/guards.md', 'the branch-guard hook\n');
  w('hooks/branch-guard.mjs', '// branch-guard\n');
  w('.ai/config.yml', 'statuses:\n  - todo\n');
  w('pins/versions.pin', '[[package]]\nname = "bevy"\n\n[[package]]\nname = "bevy_gltf"\nversion = "0.16"\n');
  const run = (args) => codeVerbRows('code', args, g);
  try {
    const bre = await run(['held.push\|Held {', '--lang', 'rust']);
    assert.match(bre[0].text, /matched as 2 alternatives/);
    assert.deepEqual(locs(bre).filter((l) => l), ['src/held.rs:1']);
    const bare = await run(['rg_screens|rg-screens', '--lang', 'rust', '--path', 'src']);
    assert.deepEqual(locs(bare), ['src/held.rs:2', 'src/held.rs:3']);
    assert.deepEqual(locs(await run(['branch-guard', '--lang', 'json,md,mjs', '-l'])).sort(), ['docs/guards.md', 'hooks/branch-guard.mjs']);
    assert.deepEqual(locs(await run(['held.push', '--lang', 'rs'])), ['src/held.rs:1'], 'a file extension names its language');
    assert.deepEqual(locs(await run(['statuses:', '--path', `${g.split(sep).join('/')}/.ai/config.yml`])), ['.ai/config.yml:1']);
    assert.match((await run(['x', '--path', 'crates/nonexistent']))[0].text, /no indexed file passes --path crates\/nonexistent/);
    assert.deepEqual(locs(await run(['name = "bevy_gltf"', '--path', 'pins/versions.pin', '-A', '1'])), ['pins/versions.pin:5', 'pins/versions.pin-6'], 'a named file the index skips is searched from disk (KIT-T452)');
    assert.deepEqual(locs(await run(['^name = "bevy"$', '--regex', '--path', 'pins/versions.pin'])), ['pins/versions.pin:2']);
    assert.match((await run(['zzz_nowhere', '--path', 'pins/versions.pin']))[0].text, /searched 1 file under .*\/pins\/versions\.pin/, 'a miss in a named unindexed file says what was read (KIT-T1563)');
    const miss = await run(['zzz_nowhere', '--path', 'src']);
    assert.deepEqual(locs(miss), [], 'a real miss has no hit rows');
    assert.match(miss[0].text, /gitignored build directories and trees outside the repo are not indexed; search one with --dir/, 'and says where an unindexed tree is searched (KIT-T749)');
    assert.deepEqual(await run(['zzz_nowhere', '--path', 'src', '--dir', g]).then((r) => r.filter((x) => /not indexed/.test(x.text))), [], 'control: a --dir search needs no such hint');
    assert.deepEqual(locs(await ftsDocLines('SELF-COMMENTING CODE', g)), ['docs/CLAUDE.md:1']);
  } finally { rmSync(g, { recursive: true, force: true }); }
});

// KIT-T1625: two callers a `q code … | head` caller search lost below the cut.
await test('a caller search piped through head sees every file: whole-identifier hits rank first, a long answer opens with its file list', async () => {
  const g = mkdtempSync(join(tmpdir(), 'ci-callers-'));
  const w = (rel, text) => { mkdirSync(dirname(join(g, rel)), { recursive: true }); writeFileSync(join(g, rel), text); };
  const many = (n, line) => Array.from({ length: n }, (_, i) => line.replace('#', String(i))).join('\n') + '\n';
  w('src/lots.rs', 'pub(crate) const LEAST_SIDE_M: f64 = 4.0;\nconst LEAST_DEPTH_SHARE: f64 = 0.5;\nconst LEAST_DEPTH_CAP_M: f64 = 20.0;\n'
    + many(5, 'fn s#() -> f64 { LEAST_SIDE_M.max(LEAST_DEPTH_SHARE) }') + 'use crate::ring::Strip;\n');
  w('src/layout/settle/lots.rs', 'use crate::lots::least_plot;\nfn a() { least_plot(); }\nfn b() { least_plot(); }\n');
  w('src/rounding.rs', 'use crate::lots::LEAST_SIDE_M;\nfn c() { LEAST_SIDE_M; }\nfn d() { LEAST_SIDE_M; }\n');
  w('src/ring.rs', 'pub fn ring() {}\n');
  w('src/trailer/lay.rs', 'use crate::ring::{ring, Strip};\nfn e() { ring(); }\n');
  for (const k of ['a', 'b', 'c', 'd', 'e']) w(`src/names/${k}.rs`, many(3, 'let n# = String::new();'));
  const head = (r) => r.slice(0, 10).map((x) => `${x.loc}  ${x.text}`).join('\n');
  try {
    const consts = await codeVerbRows('code', ['LEAST_SIDE_M|least_plot|LEAST_DEPTH', '--regex', '--path', 'src'], g);
    assert.match(consts[0].text, /^\d+ hit\(s\) in 3 file\(s\)/, 'a long answer over several files opens with its totals');
    assert.ok(head(consts).includes('rounding.rs'), 'rounding.rs is named inside the first ten lines');
    const ring = await codeVerbRows('code', ['ring::', '--path', 'src'], g);
    const files = [...new Set(locs(ring).map((l) => l.split(':')[0]))];
    assert.deepEqual(files.slice(0, 2).sort(), ['src/lots.rs', 'src/trailer/lay.rs'], 'whole-identifier hits rank above String:: and the like');
    assert.ok(head(ring).includes('src/trailer/lay.rs:1'), 'the import row itself sits inside the first ten lines');
    const one = await codeVerbRows('code', ['least_plot', '--path', 'src/layout'], g);
    assert.ok(one.every((x) => x.loc), 'a short answer carries no header row');
    const colon = await codeVerbRows('code', ['ring::', '--lang', 'rust'], g);
    assert.match(colon[0].text, /^\d+ hit\(s\) in \d+ file\(s\)/, 'a pattern ending in a colon under --lang rust answers, header first (KIT-T1626)');
    assert.ok(locs(colon).includes('src/trailer/lay.rs:1'));
    w('src/rules.rs', 'pub struct Rules {\n    pub pad_levelling: bool,\n}\n');
    assert.deepEqual(locs(await codeVerbRows('code', ['pad_levelling:', '--lang', 'rust'], g)), ['src/rules.rs:2']);
  } finally { rmSync(g, { recursive: true, force: true }); }
});

rmSync(deco, { recursive: true, force: true });
rmSync(root, { recursive: true, force: true });
rmSync(cache, { recursive: true, force: true });
console.log(`\ncode-index: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
