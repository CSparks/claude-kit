// source-shell-gate-script-comments (KIT-T2127): a comment runs nothing, so a script or command whose comment names `sh x.sh`, `cp` or `rm`
// is judged on its code. A delete by a mktemp variable stays refused (RDG-D191). Every control that keeps a real write, a hash in
// a quote or a word, or a delete shape refused stays refused.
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

// A delete whose operand a substitution supplies stays unresolved, a mktemp folder included (RDG-D191: no relaxation that a
// rebinding, a word split or a binding that may not run can turn against the gate); the way out is a delete by literal path.
refused('rm of a folder the command made with mktemp -d', 'tmp=$(mktemp -d); echo x > "$tmp/a"; rm -r "$tmp"');
refused('rm of a mktemp folder in double quotes and braces', 'tmp="$(mktemp -d -p /tmp)"; rm -rf "${tmp}"');
refused('rm of a mktemp folder bound in backticks', 'tmp=`mktemp -d`; rm -r $tmp');
refused('a mktemp variable appended to with +=', 'tmp=$(mktemp -d); tmp+=src; rm -r "$tmp"');
refused('a mktemp variable rebound by ${tmp:=}', 'tmp=$(mktemp -d); : "${tmp:=src}"; rm -r "$tmp"');
refused('an unquoted mktemp variable the shell splits', 'tmp=$(mktemp -d); rm -r $tmp');
refused('a mktemp binding that may not run', 'false && tmp=$(mktemp -d); rm -r "$tmp"');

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
  const gate = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
  const moved = (command) => spawnSync(process.execPath, [gate], { cwd: repo, env: { ...process.env, TEMP: elsewhere, TMP: elsewhere, TMPDIR: elsewhere }, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  writeFileSync(script, PROBE);
  const probe = moved(`sh ${script} ${repo.replace(/\\/g, '/')} HEAD src/a.cpp`);
  check('the gate passes the read-only probe script outside every repo', probe.status === 0, probe.stderr.slice(0, 300));
  writeFileSync(script, `${PROBE}echo x > src/a.cpp\n`);
  check('the gate refuses the same script once it writes a source file', moved(`sh ${script}`).status === 2);
  writeFileSync(script, `${PROBE}git merge-file src/a.cpp base other\n`);
  check('the gate refuses the same script once it merge-files a source file', moved(`sh ${script}`).status === 2);
  writeFileSync(script, `${PROBE}rm -r "$tmp"\n`);
  check('the gate refuses the same script when it deletes its mktemp folder by variable (delete it by literal path)', moved(`sh ${script}`).status === 2);
} finally {
  for (const dir of [repo, outside, elsewhere]) rmSync(dir, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-script-comments: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
