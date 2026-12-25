#!/usr/bin/env node
// seed-choice-gate.test.mjs — a mesh script in a RapidGame project that rolls a choice from the seed, or labels a dial
// "0 = seeded", is warned about through additionalContext and never blocked (KIT-D210).
// Run: node hooks/seed-choice-gate.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { hookFile } from './legacy/lib/hook-file.mjs';
import { seedChoices } from './lib/seed-choice-gate.mjs';

const HOOK = fileURLToPath(new URL('./pre-write.mjs', import.meta.url));
let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const repo = (prefix, ...dirs) => {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), prefix)));
  execFileSync('git', ['init', '-q'], { cwd: root });
  for (const dir of dirs) mkdirSync(join(root, dir), { recursive: true });
  return root;
};
const game = repo('kit-seed-game-', 'rapid-game/rust', 'assets/mesh-lib');
const framework = repo('kit-seed-fw-', 'rust/assets/rg-meshkit-script', 'rust/world/recipes');
const plain = repo('kit-seed-plain-', 'assets');

const run = (root, file, toolInput) => spawnSync(process.execPath, [HOOK], {
  cwd: root, input: JSON.stringify({ tool_name: 'Write', tool_input: { file_path: file, ...toolInput } }), encoding: 'utf8',
});
const context = (r) => (r.stdout ? JSON.parse(r.stdout).hookSpecificOutput.additionalContext : '');
const lines = (source) => seedChoices(source).map((h) => `${h.kind}:${h.line}`).join(',');

const ROLL = 'fn build(p) {\n    let r = rng(p.seed);\n    let kind = r.below(3);\n}\n';
const DIAL = 'fn build(p) {\n    let r = rng(p.seed);\n    let lean = r.range(-0.01, 0.01);\n}\n';

try {
  check('a roll on a seeded generator is named', lines(ROLL) === 'roll:3');
  check('the seed need not come first', lines('let r = rng(757+p.seed*103);\nlet a = r.chance(0.5);\n') === 'roll:2');
  check('a helper handed the seed counts', lines('fn f(seed) {\n  let r = rng(seed * 31 + 7);\n  r.pick([1, 2])\n}\n') === 'roll:3');
  check('an inline roll is named', lines('let style = rng(p.seed + 131).below(3);\n') === 'roll:1');
  check('nested brackets in the seed expression are followed', lines('let r = rng(p.seed + (c.x*9.0).to_int());\nr.below(2);\n') === 'roll:2');
  check('a range scatter passes', lines(DIAL) === '');
  check('a generator not built from the seed passes', lines('let r = rng(salt);\nr.below(4);\n') === '');
  check('the generator name in another function passes', lines('fn a(p) {\n  let r = rng(p.seed);\n}\nfn b(r) {\n  r.below(4)\n}\n') === '');
  check('a comment and a string pass', lines('let r = rng(p.seed);\n// r.below(3)\nlet s = "r.chance(1)";\n') === '');
  for (const label of ['Width (0 = by seed)', 'Drawers (0 = by seed, 2 to 4)', 'Body (0 seed, 1 white)', '0 means seeded', '0 = seeded']) {
    check(`the dial label "${label}" is named`, lines(`#{ name: "a", label: "${label}", min: 0 }\n`) === 'label:1');
  }
  for (const label of ['Seed', 'Gap (0.0 to 1.0)', 'Count (10 = seed rows)']) {
    check(`the dial label "${label}" passes`, lines(`#{ name: "a", label: "${label}" }\n`) === '');
  }

  const inGame = join(game, 'assets', 'mesh-lib', 'crate.rhai');
  const written = run(game, inGame, { content: ROLL });
  check('a write in a game is allowed and warned', written.status === 0 && /seed-choice/.test(context(written)) && /3: let kind = r\.below\(3\)/.test(context(written)), written.stderr);
  const launched = spawnSync(process.execPath, [hookFile('compat-run.mjs'), 'pre-write.mjs'], {
    cwd: game, encoding: 'utf8', input: JSON.stringify({ hook_event_name: 'PreToolUse', tool_name: 'Write', tool_input: { file_path: inGame, content: ROLL } }),
  });
  check('the warning reaches the agent through the launcher', launched.status === 0 && /seed-choice/.test(context(launched)), launched.stderr);
  check('the warning asks for a dial', /Declare each choice as a dial/.test(context(written)));
  check('fine scatter is silent', run(game, inGame, { content: DIAL }).stdout === '');
  check('a framework checkout is covered', /seed-choice/.test(context(run(framework, join(framework, 'rust', 'world', 'recipes', 'birch.rhai'), { content: ROLL }))));
  check('a repo without the framework is silent', run(plain, join(plain, 'assets', 'crate.rhai'), { content: ROLL }).stdout === '');
  check('another file type is silent', run(game, join(game, 'assets', 'notes.md'), { content: ROLL }).stdout === '');

  writeFileSync(inGame, DIAL);
  const edited = run(game, inGame, { old_string: 'let lean = r.range(-0.01, 0.01);', new_string: 'let lean = r.below(2);' });
  check('an edit is judged against the whole file', /3: let lean = r\.below\(2\)/.test(context(edited)), edited.stderr);
  writeFileSync(inGame, ROLL);
  check('an edit away from an earlier roll is silent', run(game, inGame, { old_string: 'fn build(p) {', new_string: 'fn build(q) {' }).stdout === '');

  writeFileSync(join(game, '.claude-kit-ignore.yaml'), 'seed-choice:\n  - "assets/**"\n');
  check('the documented exclusion lifts it', run(game, inGame, { content: ROLL }).stdout === '');
} finally {
  for (const root of [game, framework, plain]) rmSync(root, { recursive: true, force: true });
}
console.log(`\n${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
