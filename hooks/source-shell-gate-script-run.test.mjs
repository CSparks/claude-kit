// source-shell-gate-script-run (KIT-T2003): `node a.mjs` or `python a.py`, alone or behind `timeout <n>`, on a line where nothing
// is fed (every pipe ends in a reader such as `cut` or `head`, no heredoc, `<`, group or substitution) feeds no code, so a `>` to
// target/ beside a pipe elsewhere is no ambiguity. A kit verb's quoted report of such a call is text the same way, `cut` included.
// A real write still blocks: a source redirect, code piped into an interpreter, a pipe into a shell, a loop, an inline program that
// reaches a shell, a heredoc. Run: node hooks/source-shell-gate-script-run.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const RUN = 'timeout 165 node design/ui-redesign/tools/check.mjs > target/ui-check.txt 2>&1; echo exit $?';
const READS = 'q lines target/ui-check.txt --range 1-70 2>&1 | cut -c1-190; q code "GB.ED" --path design/ui-redesign/js | cut -c1-120 | head -5';
const CALL = `cd /d/dev/gridiron-blitz && ${RUN}; ${READS}`;
const REPORT_TAIL = '--project claude-kit 2>&1 | tail -2 | cut -c1-200; q show KIT-T1935 2>&1 | cut -c1-700 | head -30';
const REPORT = `cap bug 'source-shell-write refuses: ${CALL}' ${REPORT_TAIL}`;

const TEXT = [
  ['the incident: a timeout-wrapped node script, its log under target/, then two q reads', CALL],
  ['the same without timeout', CALL.replace('timeout 165 ', '')],
  ['a node script with a log and one cut pipe', 'node a.mjs > target/x.txt 2>&1; q code x | cut -c1-5'],
  ['a python script with a log and one head pipe', 'python tools/check.py > target/x.txt 2>&1; q code x | head -5'],
  ['a script with an environment assignment', 'CI=1 node a.mjs > target/x.txt 2>&1; q code x | cut -c1-5'],
  ['the incident: the cap bug report quoting the call, piped through tail and cut', REPORT],
  ['a cap bug report ending in a cut', "cap bug 'node a.mjs > target/x' --project claude-kit 2>&1 | tail -2 | cut -c1-200"],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const refuses = (command) => hits(command).length > 0;
const WRITES = [
  ['the same shape redirecting into a source file', 'timeout 165 node a.mjs > src/a.rs 2>&1; q code x | cut -c1-5'],
  ['code piped into node behind timeout', 'cat c.js | timeout 5 node - > target/x; q code x | cut -c1-5'],
  ['code piped into node in a group with a source write', 'cat c | { node - > src/a.rs; }'],
  ['a note piped into a shell beside a script run', 'node a.mjs > target/x; echo "echo x > src/a.rs" | sh'],
  ['a pipe into a shell after cut', 'node a.mjs > target/x; q code y | cut -c1-5 | sh'],
  ['a pipe into xargs node', 'echo a.mjs | xargs node a.mjs > target/x; q code y | cut -c1-5'],
  ['bare node beside a pipe', 'node > target/x; q code y | cut -c1-5'],
  ['node reading stdin beside a pipe', 'node - > target/x; q code y | cut -c1-5'],
  ['inline node that reaches a shell', `node -e "require('child_process').execSync('echo x > src/a.rs')" > target/x; q code y | cut -c1-5`],
  ['a heredoc into a shell beside a script run', "node a.mjs > target/x; q code y | cut -c1-5; bash <<'EOF'\necho x > src/a.rs\nEOF"],
  ['a script run whose name holds a substitution', 'node $(echo a.mjs) > target/x; q code y | cut -c1-5'],
  ['the cap report ending in a cut into a source file', `cap bug 'node a.mjs > target/x' --project claude-kit 2>&1 | tail -2 | cut -c1-9 > src/a.rs`],
];
for (const [name, command] of WRITES) check(`still refused: ${name}`, refuses(command));

console.log(`\nsource-shell-gate-script-run: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
