// Tests for hooks/pre-write.mjs — the code-quality gate.
//
// Length gate (KIT-T211): autocrlf checkouts hold CRLF on disk while Edit payloads arrive LF.
// The gate must match and measure in LF space; unnormalized it judges the PRE-edit file —
// passing growth through the hard limit (the KIT-T121 corridor.rs mode) and blocking shrinks.
// Magic-number gate: strings are stripped, so the literal 42s in these payloads are deliberate.
// Run: node hooks/pre-write.test.mjs

import { spawnSync, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

import { adopted, cleanup, git, hook, tmpDir } from './test-harness.mjs';

const HOOK = fileURLToPath(new URL('./pre-write.mjs', import.meta.url));
let failures = 0;
let passes = 0;

function ok(name, cond) {
  if (cond) { passes++; console.log('  ok    ' + name); }
  else { failures++; console.log('  FAIL  ' + name); }
}

function expect(name, got, want) {
  const pass = got === want;
  if (!pass) failures++;
  console.log(`  ${pass ? 'ok  ' : 'FAIL'}  ${name}${pass ? '' : `  (got=${got}, want=${want})`}`);
}

function run(cwd, toolInput) {
  const r = spawnSync(process.execPath, [HOOK], {
    input: JSON.stringify({ tool_input: toolInput }),
    cwd,
    encoding: 'utf8',
  });
  return { code: r.status, err: r.stderr || '' };
}

const repo = mkdtempSync(join(tmpdir(), 'pw-'));
execFileSync('git', ['init', '-q'], { cwd: repo });
mkdirSync(join(repo, '.ai'));

const UNDER_HARD = 500;
const OVER_HARD = 625;
const CHUNK_START = 100;
const CHUNK_END = 200;
// Comment-only filler: invisible to every fragment-scoped check, so these tests
// exercise ONLY the file-length gate.
const filler = (n) => Array.from({ length: n }, (_, i) => `// filler line ${i}`);

// A CRLF file grown past the hard limit by an LF Edit must BLOCK — pre-fix the LF
// old_string never matched the CRLF disk text and the gate measured the pre-edit file.
{
  const file = join(repo, 'grow.ts');
  writeFileSync(file, filler(UNDER_HARD).join('\r\n') + '\r\n');
  const grown = ['// filler line 10', ...filler(UNDER_HARD).map((l) => `${l} pad`), '// filler line 11'].join('\n');
  const r = run(repo, { file_path: file, old_string: '// filler line 10\n// filler line 11', new_string: grown });
  expect('CRLF file grown past the hard limit by an LF Edit blocks', r.code, 2);
  expect('…and the block names file-length', /file-length|File length/.test(r.err) ? 1 : 0, 1);
}

// A CRLF file shrunk below the hard limit by an LF Edit must PASS — pre-fix the missed
// match measured the 625-line pre-edit file and hard-blocked the shrink itself.
{
  const file = join(repo, 'shrink.ts');
  writeFileSync(file, filler(OVER_HARD).join('\r\n') + '\r\n');
  const chunk = filler(OVER_HARD).slice(CHUNK_START, CHUNK_END).join('\n');
  const r = run(repo, { file_path: file, old_string: chunk, new_string: '// compacted' });
  expect('CRLF file shrunk below the hard limit by an LF Edit is not hard-blocked', r.code === 2 ? 1 : 0, 0);
}

// Control: the plain-LF path still measures the post-edit file (KIT-T121 unchanged).
{
  const file = join(repo, 'lf.ts');
  writeFileSync(file, filler(UNDER_HARD).join('\n') + '\n');
  const grown = ['// filler line 10', ...filler(UNDER_HARD).map((l) => `${l} pad`), '// filler line 11'].join('\n');
  const r = run(repo, { file_path: file, old_string: '// filler line 10\n// filler line 11', new_string: grown });
  expect('LF control: growth past the hard limit still blocks', r.code, 2);
}

// An edit to a file already over the hard limit that adds more than the allowance blocks,
// and the message states the pre-edit length, the net lines added and the allowance.
{
  const file = join(repo, 'oversized.ts');
  writeFileSync(file, filler(OVER_HARD + 75).join('\n'));
  const r = run(repo, {
    file_path: file,
    old_string: '// filler line 10',
    new_string: '// filler line 10\n// added a\n// added b\n// added c\n// added d',
  });
  expect('oversized file, net +4 lines blocks', r.code, 2);
  ok('oversized block names the pre-edit length (700)', r.err.includes('already 700 lines'));
  ok('oversized block names the net lines added (4)', r.err.includes('adds 4 net lines'));
  ok('oversized block names the allowance (3)', r.err.includes('at most 3 net lines'));
}

// An edit that pushes a file from within the limit over it blocks, and the message says so.
{
  const file = join(repo, 'pushed.ts');
  writeFileSync(file, filler(UNDER_HARD).join('\n'));
  const grown = ['// filler line 10', ...filler(UNDER_HARD).map((l) => `${l} pad`), '// filler line 11'].join('\n');
  const r = run(repo, { file_path: file, old_string: '// filler line 10\n// filler line 11', new_string: grown });
  expect('pushed-over file blocks', r.code, 2);
  ok('pushed-over block says this edit pushes the file over the hard limit from 500 lines',
    r.err.includes('this edit pushes the file over the hard limit from 500 lines'));
  ok('pushed-over block does not claim the file was already oversized', !r.err.includes('the file was already'));
}

// replace_all takes the same normalized path.
{
  const file = join(repo, 'all.ts');
  writeFileSync(file, filler(UNDER_HARD).join('\r\n') + '\r\n');
  const r = run(repo, { file_path: file, replace_all: true, old_string: '// filler line', new_string: '// filler\n// line' });
  expect('CRLF replace_all growth past the hard limit blocks', r.code, 2);
}

// --- code-quality checks: magic numbers, prose numerics, style tokens, exclusion markers ---
try {
  const clean = adopted(false);
  const pw = (payload, cwd = clean) => hook('pre-write.mjs', { tool_input: payload }, cwd);

  ok('pre-write: throw-inducing payload fails OPEN (exit 0, not 1) and names the skipped check',
    (() => { const r = pw({ file_path: '/x/a.ts', content: 12345 }); return r.code === 0 && r.out.includes('KIT FAULT (pre-write)') && r.out.includes('additionalContext'); })());

  ok('pre-write: bare magic number blocks (non-declaration line)',
    pw({ file_path: '/x/a.ts', content: 'function f(x) {\n  return x * 1337;\n}\n' }).code === 2);
  ok('pre-write: named constant passes',
    pw({ file_path: '/x/a.ts', content: 'const FACTOR = 1337;\nconst r = compute(seed) * FACTOR;\n' }).code === 0);
  ok('pre-write: data file skipped',
    pw({ file_path: '/x/a.json', content: '{ "n": 1337 }' }).code === 0);
  ok('pre-write: RON data table skipped (KIT-T1125)',
    pw({ file_path: '/x/assets/roads/materials.ron', content: '(\n  materials: [\n    Material(name: "asphalt", colour: (0.31, 0.32, 0.35, 1.0)),\n    (0.12, 0.44, 0.91),\n  ],\n)\n' }).code === 0);
  ok('pre-write: the same colour row in code STILL blocks (KIT-T1125 control)',
    pw({ file_path: '/x/materials.ts', content: 'function colour() {\n  return mix(0.31, 0.32, 0.35);\n}\n' }).code === 2);
  ok('pre-write: doc never blocks',
    pw({ file_path: '/x/a.md', content: '# note 1337\n' }).code === 0);
  ok('pre-write: markup (.html) skips code checks (regression: brand "GTA 7")',
    pw({ file_path: '/x/i.html', content: '<title>GTA 7 — Guns, Traffic & Anarchy</title>\n' }).code === 0);

  // KIT-T032 — numerics in PROSE (strings, template literals, line and block comments) are
  // not magic constants; a bare code constant must still fail.
  ok('pre-write: numbers in a template-literal heredoc pass (KIT-T032)',
    pw({ file_path: '/x/a.ts', content: 'const out = [];\nout.push(`Budget 60-75k tokens, ~70k after the 5-line preamble.`);\n' }).code === 0);
  ok('pre-write: numbers in a line comment pass (KIT-T032)',
    pw({ file_path: '/x/a.ts', content: '// retry after 1337 ms, ceiling 9000\nconst r = compute();\n' }).code === 0);
  ok('pre-write: numbers in a block comment pass (KIT-T032)',
    pw({ file_path: '/x/a.ts', content: '/* threshold 1337\n   ceiling 9000 */\nconst r = compute();\n' }).code === 0);
  ok('pre-write: bare code constant still blocks even with prose numbers present (KIT-T032)',
    pw({ file_path: '/x/a.ts', content: 'function f(x) {\n  return x * 1337; // was 9000 before\n}\n' }).code === 2);

  // KIT-T077 — precision: named/data/radix/regex idioms pass; real magic still blocks.
  ok('pre-write: multi-line const array data rows pass (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'const DIMS = [\n  1920,\n  1080,\n];\n' }).code === 0);
  ok('pre-write: named default parameter passes (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'function retry(fn, attempts = 5) {\n  return fn(attempts);\n}\n' }).code === 0);
  ok('pre-write: mid-line named assignment passes (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'if (!opts.timeout) opts.timeout = 5000;\n' }).code === 0);
  ok('pre-write: parseInt radix passes (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'export function toInt(s) {\n  return parseInt(s, 10);\n}\n' }).code === 0);
  ok('pre-write: regex-literal quantifiers pass after = (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'export function f(id) {\n  const ok = /^x{4}-y{6}$/;\n  return ok.test(id);\n}\n' }).code === 0);
  ok('pre-write: regex-literal after return passes (KIT-T077)',
    pw({ file_path: '/x/a.ts', content: 'export function isId(s) {\n  return /^[a-z]{8}$/.test(s);\n}\n' }).code === 0);
  ok('pre-write: division by a magic number STILL blocks (KIT-T077 non-regression)',
    pw({ file_path: '/x/a.ts', content: 'export function third(x) {\n  return x / 3;\n}\n' }).code === 2);
  ok('pre-write: comparison to a magic number STILL blocks (KIT-T077 non-regression)',
    pw({ file_path: '/x/a.ts', content: 'export function gone(s) {\n  return s.status === 404;\n}\n' }).code === 2);

  // KIT-T1117, KIT-T1173 — 0, 1, 2 in any signed or float spelling are trivial; everything else blocks.
  const floatLit = (lit, ext = 'ts') => pw({ file_path: `/x/a.${ext}`, content: `export function f(x) {\n  return x > ${lit};\n}\n` }).code;
  for (const lit of ['0', '1', '2', '-1', '-2', '0.0', '1.0', '2.0', '0.0f', '1.0f', '2.0f', '2.0F', '0.f', '1.f', '2.f', '-1.0', '-2.0f']) {
    ok(`pre-write: trivial literal ${lit} passes (KIT-T1173)`, floatLit(lit, 'h') === 0);
  }
  for (const lit of ['0.5', '3', '3.0', '3.14', '63.5', '0.37', '100', '-0.37', '1.5', '20.0', '1e3', '2e-5', '0xFF', '0x1', '0b101']) {
    ok(`pre-write: magic literal ${lit} STILL blocks (KIT-T1173)`, floatLit(lit, 'h') === 2);
  }
  ok('pre-write: 2.0 inside a smoothstep expression passes (KIT-T1173)',
    pw({ file_path: '/x/Shapes.cpp', content: 'double smooth(double t) {\n  return t * t * (kSmoothBase - 2.0 * t);\n}\n' }).code === 0);
  ok('pre-write: 63.5 in a multiplication blocks (KIT-T1173 control)',
    pw({ file_path: '/x/Shapes.cpp', content: 'double f(double t) {\n  return 63.5 * t;\n}\n' }).code === 2);

  ok('pre-write: a .caddy redirect with a dated URL path passes (KIT-T732)',
    pw({ file_path: '/x/site.caddy', content: 'redir /2018/02/26/thing-hasnt-taken-russian-hackers-yet-ok-lets-update/ /posts/ permanent\nheader Cache-Control max-age=31536000\n' }).code === 0);
  ok('pre-write: digits in a URL path token in code pass (KIT-T732)',
    pw({ file_path: '/x/a.ts', content: 'export function f() {\n  go /2018/02/26/post/ now;\n}\n' }).code === 0);
  ok('pre-write: division without spaces by a magic number STILL blocks (KIT-T732 control)',
    pw({ file_path: '/x/a.ts', content: 'export function minutes(x) {\n  return x/60;\n}\n' }).code === 2);
  ok('pre-write: plain css one-off literals pass (no first-class variables)',
    pw({ file_path: '/x/a.css', content: '.a { font-size: 30px; font-weight: 700; }\n' }).code === 0);
  ok('pre-write: scss reused literal hardcoded blocks (should be a token)',
    pw({ file_path: '/x/a.scss', content: '.a{padding:24px}.b{margin:24px}.c{gap:24px}\n' }).code === 2);
  ok('pre-write: scss reused color hardcoded blocks (should be a token)',
    pw({ file_path: '/x/a.scss', content: '.a{color:#3366ff}.b{border-color:#3366ff}.c{background:#3366ff}\n' }).code === 2);
  ok('pre-write: scss literal declared as variable passes',
    pw({ file_path: '/x/a.scss', content: '$gap: 24px;\n.a{padding:$gap}.b{margin:$gap}.c{gap:$gap}\n' }).code === 0);

  // KIT-T084 — file-level marker with trailing prose. The glued em-dash form is the one the
  // \S+ → [\w*-]+ fix rescued.
  const magic = 'function f(x) {\n  return x * 1337;\n}\n'; // blocks without a marker
  ok('pre-write KIT-T084: file marker `magic-numbers — prose` (space before em-dash) suppresses',
    pw({ file_path: '/x/shader.wgsl', content: '// claude-kit-ignore-file magic-numbers — WGSL literals are idiomatic\n' + magic }).code === 0);
  ok('pre-write KIT-T084: file marker `magic-numbers—prose` (glued em-dash) suppresses',
    pw({ file_path: '/x/shader.wgsl', content: '// claude-kit-ignore-file magic-numbers—WGSL literals are idiomatic\n' + magic }).code === 0);
  ok('pre-write KIT-T084: file marker `magic-numbers (reason)` (parenthesised reason) suppresses',
    pw({ file_path: '/x/shader.wgsl', content: '// claude-kit-ignore-file magic-numbers (shader constants are idiomatic)\n' + magic }).code === 0);

  // KIT-T084 — .claude-kit-ignore.yaml is read from the NEAREST git root: a submodule's yaml
  // covers files inside it, and the superproject (no yaml) still blocks.
  {
    const superDir = tmpDir('kit-super-');
    git(['init', '-q'], superDir);
    const subDir = join(superDir, 'sub');
    mkdirSync(subDir);
    git(['init', '-q'], subDir);
    writeFileSync(join(subDir, '.claude-kit-ignore.yaml'), 'magic-numbers:\n  - "**/*.wgsl"\n');

    ok('pre-write KIT-T084: .claude-kit-ignore.yaml glob honored from submodule git root',
      pw({ file_path: join(subDir, 'lighting.wgsl'), content: magic }, subDir).code === 0);
    ok('pre-write KIT-T084: no yaml at superproject root does not leak into submodule glob check',
      pw({ file_path: join(superDir, 'toplevel.ts'), content: magic }, superDir).code === 2);
  }

  // KIT-T057 — the legacy .claudekit-ignore is retired: it warns with the migration and no
  // longer bypasses the gate.
  {
    const legacy = adopted(false);
    writeFileSync(join(legacy, '.claudekit-ignore'), '');
    const r = pw({ file_path: join(legacy, 'a.ts'), content: 'function f(x) {\n  return x * 1337;\n}\n' }, legacy);
    ok('pre-write: legacy .claudekit-ignore no longer bypasses (still blocks)', r.code === 2);
    ok('pre-write: legacy marker warns with the yaml migration', r.out.includes('RETIRED') && r.out.includes('.claude-kit-ignore.yaml'));
  }
  // write_policy.forbidden: a project declares files an agent must never write. The block is
  // loud, first, and lifted only by a per-path carve-out under `forbidden-path`.
  {
    const policed = realpathSync.native(adopted(false)); // git reports the long path form
    writeFileSync(
      join(policed, '.ai', 'config.yml'),
      'write_policy:\n  forbidden:\n    - glob: "**/*.ts"\n      reason: "editor is native Rust; TypeScript is a port reference only"\n    - glob: "**/*.tsx"\n      reason: "same"\n',
    );
    const clean = 'export function f(x: number): number {\n  return x + 1;\n}\n';
    const ts = pw({ file_path: join(policed, 'ts', 'editor.ts'), content: clean }, policed);
    ok('pre-write: write_policy.forbidden blocks a TypeScript write', ts.code === 2);
    ok('pre-write: the forbidden block names the glob and the reason', ts.out.includes('**/*.ts') && ts.out.includes('port reference'));
    ok('pre-write: the forbidden block is loud', ts.out.includes('MUST NOT BE WRITTEN'));
    const tsx = pw({ file_path: join(policed, 'ts', 'App.tsx'), old_string: 'a', new_string: 'b' }, policed);
    ok('pre-write: write_policy.forbidden blocks an Edit as well as a Write', tsx.code === 2);
    const rs = pw({ file_path: join(policed, 'rust', 'editor.rs'), content: 'pub fn f(x: i32) -> i32 {\n    x + 1\n}\n' }, policed);
    ok('pre-write: a file outside the forbidden globs passes', rs.code === 0);
    writeFileSync(join(policed, '.claude-kit-ignore.yaml'), 'forbidden-path:\n  - "ts/server/**"\n');
    const carved = pw({ file_path: join(policed, 'ts', 'server', 'index.ts'), content: clean }, policed);
    ok('pre-write: a per-path carve-out under forbidden-path lifts the block', carved.code === 0);
    const stillBlocked = pw({ file_path: join(policed, 'ts', 'editor.ts'), content: clean }, policed);
    ok('pre-write: the carve-out lifts only its own path', stillBlocked.code === 2);
  }
} finally {
  cleanup();
}

console.log(`\npre-write: ${failures ? `FAILURES (${failures})` : 'all pass'}, ${passes} code-quality assertions passed`);
process.exit(failures ? 1 : 0);
