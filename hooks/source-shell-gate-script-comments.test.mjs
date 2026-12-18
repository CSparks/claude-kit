// source-shell-gate-script-comments (KIT-T2127): a comment runs nothing, so a script or command whose comment names `sh x.sh`, `cp` or `rm`
// is judged on its code; `rm -r "$tmp"` of a folder the command made with `mktemp -d` removes only what it made. Every control that
// keeps a real write, an inline-quoted hash, a rebound variable or another delete shape refused stays refused.
// Run: node hooks/source-shell-gate-script-comments.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' }).filter((h) => !h.outsideTo);
const refused = (name, command) => check(`refused: ${name}`, hits(command).length > 0, command);
const passed = (name, command) => check(`passes: ${name}`, hits(command).length === 0, JSON.stringify(hits(command)));

passed('a comment line naming sh and angle-bracket operands', '# Usage: sh merge_probe.sh <repo> <rev> <path>...');
passed('a comment line naming cp into a source file', '# cp other.cpp src/a.cpp');
passed('a comment line naming rm of a source folder', '# rm -rf src');
passed('a trailing comment naming a write', 'echo hi # cp a.cpp src/b.cpp');
passed('comment lines around a harmless command', '# one\n# Usage: sh x.sh <a> <b>\necho hi\n# two: git merge-file src/a.cpp b o');
refused('a write after a comment line', '# note\necho x > src/a.cpp');
refused('a write whose quoted text holds a hash', 'echo "a # b" > src/a.cpp');
refused('a quote inside a comment hides nothing (shells disagree where the comment ends)', "echo hi # ' ; cat > src/a.cpp ; echo '");
passed('the probe script comment with backticks and angle brackets', '# the three-way merge `git checkout -m` would make (base = the pin, ours = the working\n# file, theirs = <rev>), done on temp copies outside the repo: prints whether it conflicts');
refused('a hash inside a word is no comment', 'echo x#y > src/a.cpp');
refused('a write after a trailing comment on the line before', 'echo hi # note\ncp a.cpp src/b.cpp');
refused('a hash in single quotes does not hide the command after it', "echo '#' ; cp a.cpp src/b.cpp");

passed('rm of a folder the command made with mktemp -d', 'tmp=$(mktemp -d); echo x > "$tmp/a"; rm -r "$tmp"');
passed('rm of a mktemp folder in double quotes and braces', 'tmp="$(mktemp -d -p /tmp)"; rm -rf "${tmp}"');
passed('rm of a mktemp folder bound in backticks', 'tmp=`mktemp -d`; rm -r $tmp');
refused('a mktemp variable deleted before it is bound', 'rm -r "$tmp"; tmp=$(mktemp -d)');
refused('a mktemp variable bound twice', 'tmp=$(mktemp -d); tmp=src; rm -r "$tmp"');
refused('a mktemp -u name (nothing is made)', 'tmp=$(mktemp -u); rm -r "$tmp"');
refused('a variable bound to another command', 'tmp=$(echo src); rm -r "$tmp"');
refused('a path below the mktemp folder', 'tmp=$(mktemp -d); rm -r "$tmp/../src"');
refused('another variable beside a mktemp one', 'tmp=$(mktemp -d); rm -r "$other"');
refused('a mktemp variable rebound by read', 'tmp=$(mktemp -d); read tmp; rm -r "$tmp"');
refused('a mktemp variable rebound by a for loop', 'tmp=$(mktemp -d); for tmp in src; do rm -r "$tmp"; done');
refused('a mktemp variable beside eval', 'tmp=$(mktemp -d); eval "tmp=src"; rm -r "$tmp"');
refused('a mktemp variable of a command with a nested substitution', 'tmp=$(mktemp -d -p "$(echo src)"); rm -r "$tmp"');

const PROBE = [
  '#!/bin/sh',
  '# For each path, the three-way merge done on temp copies outside the repo.',
  '# Usage: sh merge_probe.sh <repo> <rev> <path>...',
  'repo=$1; rev=$2; shift 2',
  'here=$(dirname -- "$0")',
  'tmp=$(mktemp -d -p "$here")',
  'for p in "$@"; do',
  '  git -C "$repo" show "HEAD:$p" > "$tmp/base"',
  '  git merge-file -p "$tmp/ours" "$tmp/base.lf" "$tmp/theirs.lf" > "$tmp/merged"',
  '  echo "$p: conflicts=$?"',
  'done',
  'rm -r "$tmp"',
  '',
].join('\n');

const repo = mkdtempSync(join(tmpdir(), 'kit-scriptcomments-'));
const outside = mkdtempSync(join(tmpdir(), 'kit-scriptcomments-o-'));
const elsewhere = mkdtempSync(join(tmpdir(), 'kit-scriptcomments-e-'));
try {
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'));
  mkdirSync(join(repo, 'src'));
  const script = join(outside, 'merge_probe.sh').replace(/\\/g, '/');
  const gate = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
  const moved = (command) => spawnSync(process.execPath, [gate], { cwd: repo, env: { ...process.env, TEMP: elsewhere, TMP: elsewhere, TMPDIR: elsewhere }, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  writeFileSync(script, PROBE);
  const probe = moved(`sh ${script} ${repo.replace(/\\/g, '/')} HEAD src/a.cpp`);
  check('the gate passes the read-only probe script outside every repo', probe.status === 0, probe.stderr.slice(0, 300));
  writeFileSync(script, `${PROBE}echo x > src/a.cpp\n`);
  check('the gate refuses the same script once it writes a source file', moved(`sh ${script}`).status === 2);
  writeFileSync(script, `${PROBE}git merge-file src/a.cpp base other\n`);
  check('the gate refuses the same script once it merge-files a source file', moved(`sh ${script}`).status === 2);
  writeFileSync(script, `${PROBE}rm -r "$tmp/../src"\n`);
  check('the gate refuses the same script once it deletes below the mktemp folder', moved(`sh ${script}`).status === 2);
} finally {
  for (const dir of [repo, outside, elsewhere]) rmSync(dir, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-script-comments: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
