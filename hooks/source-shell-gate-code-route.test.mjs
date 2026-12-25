// source-shell-gate-code-route (KIT-T2176, KIT-T2186): a perl program that only matches and prints passes whatever its
// pattern holds; a refusal of words or code inside an inline program prints the route that works; real writes stay refused.
// Run: node hooks/source-shell-gate-code-route.test.mjs

import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { CODE_ROUTE } from './legacy/lib/code-route.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const refused = (command) => shellSourceWrites(command, { shell: 'bash' }).length > 0;

for (const [name, command] of [
  ['perl printing lines that hold an arrow', `perl -ne 'print if /a->b/' src/a.rs`],
  ['perl matching a path separator', `perl -ne '/Foo::bar/ && print' src/a.rs`],
]) check(`${name} passes`, !refused(command));

for (const [name, command] of [
  ['perl editing in place', `perl -i -ne 'print if /a->b/' src/a.rs`],
  ['perl editing in place with -pi', `perl -pi -e 's/a/b/' src/a.rs`],
  ['perl editing in place with a backup', `perl -i.bak -ne 'print if /a->b/' src/a.rs`],
  ['perl editing in place with -ni', `perl -ni -e 'print if /a->b/' src/a.rs`],
  ['a second program after a match-only one', `perl -ne 'print if /a->b/' -e 'unlink q(src/a.rs)' x`],
  ['perl removing beside the match', `perl -ne 'print if /a->b/; unlink "src/a.rs"' x`],
  ['code run inside the pattern', `perl -ne 'print if /@{[unlink q(x)]}/' src/a.rs`],
  ['the output redirected onto source', `perl -ne 'print if /a->b/' src/a.rs > src/b.rs`],
]) check(`${name} stays refused`, refused(command));

const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
const KIT_ROOT = fileURLToPath(new URL('..', import.meta.url));
const block = (command) => spawnSync(process.execPath, [HOOK], { cwd: KIT_ROOT, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });

// A read-only program whose words the check reads as a copy, and three real writes of the same shape.
const COUNTS = `python - <<'E'\nimport json\nt = {}\nprint(sum(t[x]["kinds"]["copy"] for x in t), max(t[x] for x in t))\nE`;
const counted = block(COUNTS);
check('the read-only counting program is still refused, and told the route', counted.status === 2 && counted.stderr.includes(CODE_ROUTE));
for (const [name, command] of [
  ['a heredoc program writing source', `python - <<'E'\nopen('src/a.py', 'w').write('x')\nE`],
  ['a heredoc program copying onto source', `python - <<'E'\nimport shutil\nshutil.copy('a', 'src/a.py')\nE`],
  ['a copy command after the program', `python - <<'E'\nprint(1)\nE\ncp a src/a.rs`],
]) check(`${name} stays refused`, block(command).status === 2);

const given = block(`node -e "require('fs').writeFileSync(process.argv[2], '')" src/a.rs`);
check('a code refusal names the reason and the route', given.status === 2 && given.stderr.includes('handed to an interpreter') && given.stderr.includes(CODE_ROUTE));
check('and prints no quoting advice', !given.stderr.includes('single quotes') && !given.stderr.includes('Ambiguous'));

console.log(`\nsource-shell-gate-code-route: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
