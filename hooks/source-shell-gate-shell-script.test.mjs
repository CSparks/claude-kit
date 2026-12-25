// source-shell-gate-shell-script (KIT-T2116): a shell script file run by bash, sh, zsh, dash or ksh is judged by its body, as a heredoc
// body is: a write of a source file in it refuses the run, and so does `git merge-file` into one. A script that writes only build
// output, scratch or nothing passes, and so does `git merge-file -p`. Scripts are read from the temp dir and from any path outside every
// adopted repo; one inside an adopted repo is not judged (KIT-T2116). The shell's argv and the merge-file operands are parsed, and a
// script or target the scan cannot name refuses (KIT-T2119).
// Run: node hooks/source-shell-gate-shell-script.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { mergeFileHits } from './lib/merge-file-hits.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};

const SCRIPTS = {
  '/s/merge.sh': 'set -e\ngit merge-file src/a.cpp base.cpp other.cpp\ngit merge-file src/b.cpp base.cpp other.cpp\n',
  '/s/redirect.sh': 'echo x > src/a.cpp\n',
  '/s/copy.sh': 'cp other.cpp src/a.cpp\n',
  '/s/sed.sh': 'sed -i s/a/b/ src/a.cpp\n',
  '/s/loop.sh': 'for f in a b; do echo $f >> src/$f.cpp; done\n',
  '/s/cd.sh': 'cd src\necho x > a.cpp\n',
  '/s/build.sh': 'cp target/debug/p.exe target/q.exe\necho done > target/log.txt\n',
  '/s/read.sh': 'cat src/a.cpp | wc -l\ngit merge-file -p src/a.cpp base.cpp other.cpp > target/merged.txt\n',
  '/s/again.sh': 'bash /s/again.sh\n',
  '/s/nested.sh': 'bash /s/redirect.sh\n',
  '/tmp/t/b.sh': 'echo done > target/log.txt\n',
  '/tmp/t/w.sh': 'echo x > src/a.cpp\n',
  '/tmp/t/dir/ok.sh': 'echo hi\n',
};
const readScript = (path) => SCRIPTS[path.replace(/\\/g, '/')] || '';
const hits = (command) => shellSourceWrites(command, { shell: 'bash', readScript }).filter((h) => !h.outsideTo);

const REFUSED = [
  ['git merge-file into two tracked files', 'bash /s/merge.sh'],
  ['a redirect', 'sh /s/redirect.sh'],
  ['a copy over a source file', 'zsh /s/copy.sh'],
  ['an in-place sed', 'dash /s/sed.sh'],
  ['a write in a loop', 'ksh /s/loop.sh'],
  ['a cd into the source folder first', 'bash /s/cd.sh'],
  ['bash with an option before the script', 'bash -e /s/redirect.sh'],
  ['a script that runs another script', 'bash /s/nested.sh'],
  ['a script run after a plain command', 'cd /repo && bash /s/merge.sh'],
  ['the script run with arguments', 'bash /s/redirect.sh one two'],
  ['git merge-file typed directly', 'git merge-file src/a.cpp base.cpp other.cpp'],
  // KIT-T2119: the shell's own argv is parsed, never guessed
  ['-o NAME before the script', 'bash -o pipefail /s/redirect.sh'],
  ['-O NAME before the script', 'bash -O extglob /s/redirect.sh'],
  ['-eo NAME in a cluster before the script', 'bash -eo pipefail /s/redirect.sh'],
  ['--rcfile FILE before the script', 'bash --rcfile /s/build.sh /s/redirect.sh'],
  ['--init-file FILE before the script', 'bash --init-file /s/build.sh /s/redirect.sh'],
  ['-c after the script is the script\'s own argument', 'bash /s/redirect.sh -c'],
  ['-- before the script', 'bash -- /s/redirect.sh'],
  ['an option that wants a value and has none', 'bash -o'],
  ['an option the scan cannot place', 'bash -$flag /s/build.sh'],
  ['a script path a variable supplies', 'bash $SCRIPT'],
  ['a script that cannot be read', 'bash /s/missing.sh'],
  ['a script that runs itself past the depth limit', 'bash /s/again.sh'],
  ['git merge-file after -L labels', 'git merge-file -L ours -L base -L theirs src/a.cpp base.cpp other.cpp'],
  ['git merge-file after -Llabel', 'git merge-file -Lours src/a.cpp base.cpp other.cpp'],
  ['git merge-file after --diff-algorithm ALG', 'git merge-file --diff-algorithm patience src/a.cpp base.cpp other.cpp'],
  ['git merge-file after --marker-size N', 'git merge-file --marker-size 5 src/a.cpp base.cpp other.cpp'],
  ['git merge-file behind a spaced --git-dir', 'git --git-dir .git merge-file src/a.cpp base.cpp other.cpp'],
  ['git merge-file behind a spaced --work-tree', 'git --work-tree . merge-file src/a.cpp base.cpp other.cpp'],
  ['git merge-file behind -C DIR', 'git -C . merge-file src/a.cpp base.cpp other.cpp'],
  ['git merge-file behind an assigned variable', 'GIT_X=1 git merge-file src/a.cpp base.cpp other.cpp'],
  ['git merge-file with no file operand', 'git merge-file'],
  ['git merge-file with only valued options', 'git merge-file -L ours'],
  ['git merge-file whose target a variable supplies', 'git merge-file $TARGET base.cpp other.cpp'],
  // KIT-T2130: the scan reads a script before the command runs, so a script the command writes first is unread
  ['a heredoc-written benign script run by name in the same command', "cat > /tmp/authored.sh <<'EOF'\necho hi\nEOF\nbash /tmp/authored.sh"],
  ['a read of the script before it runs', 'cat /tmp/t/b.sh && bash /tmp/t/b.sh'],
  ['a cd to its folder and a listing before it runs', 'cd /tmp/t && ls /tmp/t && bash /tmp/t/b.sh'],
  ['a chmod before it runs', 'chmod +x /tmp/t/b.sh && bash /tmp/t/b.sh'],
  ['a copy over a benign script, then run', 'cp /tmp/t/w.sh /tmp/t/b.sh && bash /tmp/t/b.sh'],
  ['a move over a benign script, then run', 'mv /tmp/t/w.sh /tmp/t/b.sh && bash /tmp/t/b.sh'],
  ['a redirect over a benign script, then run', "echo 'echo x > src/a.cpp' > /tmp/t/b.sh; bash /tmp/t/b.sh"],
  ['a cat redirect over a benign script, then run', 'cat /tmp/t/w.sh > /tmp/t/b.sh && sh /tmp/t/b.sh'],
  ['a tee over a benign script, then run', "printf 'x' | tee /tmp/t/b.sh; bash /tmp/t/b.sh"],
  ['an in-place sed on a benign script, then run', 'sed -i s/a/b/ /tmp/t/b.sh && sh /tmp/t/b.sh'],
  ['node code writing the script, then run', 'node -e "require(\'fs\').writeFileSync(\'/tmp/t/b.sh\',\'x\')" && bash /tmp/t/b.sh'],
  ['a copy of a folder holding the script, then run', 'cp -r /tmp/t/new /tmp/t/dir && bash /tmp/t/dir/ok.sh'],
  ['a copy whose destination a variable supplies, then run', 'cp /tmp/t/w.sh "$DEST" && bash /tmp/t/b.sh'],
  ['a script a heredoc wrote and another command then overwrote', "cat > /tmp/t/h.sh <<'EOF'\necho hi\nEOF\ncp /tmp/t/w.sh /tmp/t/h.sh\nbash /tmp/t/h.sh"],
  ['--object-id as the value of -L', 'git merge-file -L --object-id src/a.cpp base.cpp other.cpp'],
  ['--object-id as the value of --diff-algorithm', 'git merge-file --diff-algorithm --object-id src/a.cpp base.cpp other.cpp'],
  ['--object-id as the value of --marker-size', 'git merge-file --marker-size --object-id src/a.cpp base.cpp other.cpp'],
  ['--object-id after the -- that ends the options', 'git merge-file -- src/a.cpp --object-id base.cpp'],
  ['--stdout as the value of -L', 'git merge-file -L --stdout src/a.cpp base.cpp other.cpp'],
];
for (const [name, command] of REFUSED) check(`refused: ${name}`, hits(command).length > 0, command);

const PASSED = [
  ['a script that writes only build output', 'bash /s/build.sh'],
  ['a script that only reads, and merges to stdout', 'bash /s/read.sh'],
  ['an inline command string', 'bash -c "echo hi"'],
  ['an inline command string with a script-looking $0', 'bash -c "echo hi" /s/redirect.sh'],
  ['options only (a shell on stdin)', 'bash -x'],
  ['a shell with no arguments', 'bash'],
  ['a shell that reads stdin', 'bash -s'],
  ['the -o value is not the script', 'bash -o pipefail /s/build.sh'],
  ['a copy of another file before it runs', 'cp /tmp/t/w.sh /tmp/t/other.txt && bash /tmp/t/b.sh'],
  ['git merge-file --object-id after a -L label', 'git merge-file -L x --object-id aaaa bbbb cccc'],
  ['git merge-file with labels and -p', 'git merge-file -L a -L b -L c -p src/a.cpp base.cpp other.cpp'],
  ['git merge-file --object-id', 'git merge-file --object-id aaaa bbbb cccc'],
  ['git merge-file in a commit message after -m', 'git commit -m "git merge-file -L x src/a.cpp"'],
  ['git merge-file to stdout', 'git merge-file -p src/a.cpp base.cpp other.cpp > target/m.txt'],
  ['git merge-file --stdout', 'git merge-file --stdout src/a.cpp base.cpp other.cpp > target/m.txt'],
  ['a commit message that names git merge-file and a source path', 'git commit -m "use git merge-file src/a.cpp for this"'],
  ['git merge-file into a build folder', 'git merge-file target/a.cpp base.cpp other.cpp'],
];
for (const [name, command] of PASSED) check(`passes: ${name}`, hits(command).length === 0, command);

// The merge-file reader alone (the gate's git-call policy refuses some global options before it is asked).
const direct = (text) => mergeFileHits(text, { hit: (path) => ({ path }), ambiguous: undefined });
const target = (text) => direct(text).map((h) => h.path);
check('direct: a spaced --git-dir is skipped to the target', target('git --git-dir .git merge-file src/a.cpp b o').join() === 'src/a.cpp');
check('direct: a spaced --work-tree and -C are skipped to the target', target('git --work-tree . -C x merge-file src/a.cpp b o').join() === 'src/a.cpp');
check('direct: -L labels are skipped to the target', target('git merge-file -L a -L b -L c src/a.cpp b o').join() === 'src/a.cpp');
check('direct: a quoted -L label with a space is one word', target('git merge-file -L "our side" src/a.cpp b o').join() === 'src/a.cpp');
check('direct: --diff-algorithm and --marker-size values are skipped', target('git merge-file --diff-algorithm patience --marker-size 9 src/a.cpp b o').join() === 'src/a.cpp');
check('direct: -pL label sends the result to stdout', target('git --git-dir .git merge-file -pL x src/a.cpp b o').length === 0);
check('direct: --stdout behind a spaced --git-dir names no target', target('git --git-dir .git merge-file --stdout src/a.cpp b o').length === 0);
check('direct: a -Llabel is no -p', target('git merge-file -Lpick src/a.cpp b o').join() === 'src/a.cpp');
check('direct: no target is an ambiguous hit', direct('git merge-file -L x')[0]?.ambiguous === true);
check('direct: a variable target is an ambiguous hit', direct('git merge-file $F b o')[0]?.ambiguous === true);
check('direct: another git subcommand is no merge-file', direct('git --git-dir .git status src/a.cpp').length === 0);

const repo = mkdtempSync(join(tmpdir(), 'kit-shellscript-'));
try {
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'));
  mkdirSync(join(repo, 'src'));
  writeFileSync(join(repo, 'src', 'a.cpp'), 'int x;\n');
  const scratch = mkdtempSync(join(tmpdir(), 'kit-shellscript-s-'));
  const script = join(scratch, 'merge_in_place.sh').replace(/\\/g, '/');
  writeFileSync(script, 'git merge-file src/a.cpp base.cpp other.cpp\n');
  const gate = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
  const run = (command) => spawnSync(process.execPath, [gate], { cwd: repo, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  const blocked = run(`bash ${script}`);
  check('the gate refuses a scratch script that merge-files a tracked source file', blocked.status === 2 && /source-shell-write/.test(blocked.stderr), blocked.stderr.slice(0, 200));
  writeFileSync(script, 'echo hi > target/log.txt\n');
  check('the gate passes a scratch script that writes only build output', run(`bash ${script}`).status === 0);
  // A script outside every repo and outside the temp dir (the gate's temp dir is moved elsewhere) is read; one inside an adopted repo is not.
  const elsewhere = mkdtempSync(join(tmpdir(), 'kit-shellscript-e-'));
  const moved = (command) => spawnSync(process.execPath, [gate], { cwd: repo, env: { ...process.env, TEMP: elsewhere, TMP: elsewhere, TMPDIR: elsewhere }, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  writeFileSync(script, 'git merge-file src/a.cpp base.cpp other.cpp\n');
  const outsideBlocked = moved(`bash ${script}`);
  check('the gate refuses a script outside every repo and outside the temp dir that merge-files a tracked file', outsideBlocked.status === 2 && /source-shell-write/.test(outsideBlocked.stderr), outsideBlocked.stderr.slice(0, 200));
  writeFileSync(script, 'echo hi > target/log.txt\n');
  check('the gate passes that script when it writes only build output', moved(`bash ${script}`).status === 0);
  check('the gate refuses a script outside every repo that does not exist', moved(`bash ${join(scratch, 'gone.sh').replace(/\\/g, '/')}`).status === 2);
  const git = (...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: repo, stdio: 'ignore' });
  const inRepo = (name) => join(repo, name).replace(/\\/g, '/');
  const MERGE = 'git merge-file src/a.cpp base.cpp other.cpp\n';
  const tracked = inRepo('merge_tracked.sh');
  writeFileSync(tracked, MERGE);
  git('add', 'merge_tracked.sh');
  git('commit', '-q', '-m', 'init');
  check('the gate leaves a committed, unchanged script of an adopted repo unjudged', moved(`bash ${tracked}`).status === 0);
  writeFileSync(tracked, `${MERGE}echo more\n`);
  check('the gate judges a tracked script changed since its commit', moved(`bash ${tracked}`).status === 2);
  git('update-index', '--assume-unchanged', 'merge_tracked.sh');
  check('the gate judges a tracked script edited under assume-unchanged', moved(`bash ${tracked}`).status === 2);
  git('update-index', '--no-assume-unchanged', 'merge_tracked.sh');
  git('update-index', '--skip-worktree', 'merge_tracked.sh');
  check('the gate judges a tracked script edited under skip-worktree', moved(`bash ${tracked}`).status === 2);
  git('update-index', '--no-skip-worktree', 'merge_tracked.sh');
  git('checkout', '--', 'merge_tracked.sh');
  check('the gate leaves the script unjudged again once it matches its commit', moved(`bash ${tracked}`).status === 0);
  const quiet = inRepo('ga.sh');
  writeFileSync(quiet, 'echo hello\n');
  git('add', 'ga.sh');
  git('commit', '-q', '-m', 'ga');
  const globbed = inRepo('g[a].sh');
  writeFileSync(globbed, MERGE);
  check('the gate judges an untracked script whose name is a glob that matches a committed file', moved(`bash "${globbed}"`).status === 2);
  check('the gate leaves the committed file that glob matches unjudged', moved(`bash ${quiet}`).status === 0);
  const untracked = inRepo('merge_untracked.sh');
  writeFileSync(untracked, MERGE);
  check('the gate judges an untracked script inside an adopted repo', moved(`bash ${untracked}`).status === 2);
  mkdirSync(join(repo, 'target'));
  const built = inRepo('target/merge_built.sh');
  writeFileSync(built, MERGE);
  check('the gate judges an untracked script under target/', moved(`bash ${built}`).status === 2);
  git('add', '-f', 'target/merge_built.sh');
  git('commit', '-q', '-m', 'force');
  check('the gate judges a script under target/ even when tracked', moved(`bash ${built}`).status === 2);
  check('the gate refuses a script of an adopted repo that does not exist', moved(`bash ${inRepo('gone.sh')}`).status === 2);
  const spaced = mkdtempSync(join(tmpdir(), 'kit shell script spaced ')).replace(/\\/g, '/');
  writeFileSync(`${spaced}/merge.sh`, MERGE);
  writeFileSync(`${spaced}/quiet.sh`, 'echo hello\n');
  const realHits = (command) => shellSourceWrites(command, { shell: 'bash' }).filter((h) => !h.outsideTo);
  check('a quoted script path with a space is one operand: its merge-file is refused', realHits(`bash "${spaced}/merge.sh"`).some((h) => h.path === 'src/a.cpp'));
  check('a quoted script path with a space that only prints passes', realHits(`bash "${spaced}/quiet.sh" one two`).length === 0);
  rmSync(spaced, { recursive: true, force: true });
  // KIT-T2260: a `cd` into the folder that holds the script only moves the shell, so it may not count as a write of the script.
  const home = mkdtempSync(join(tmpdir(), 'kit-shellscript-h-'));
  const at = repo.replace(/\\/g, '/');
  // The call starts in another adopted repo, as a session whose project is not the script's does.
  execFileSync('git', ['init', '-q'], { cwd: home });
  mkdirSync(join(home, '.ai'));
  const from = (command) => spawnSync(process.execPath, [gate], { cwd: home, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  writeFileSync(inRepo('target/quiet.sh'), 'echo hello\n');
  writeFileSync(inRepo('target/outer.sh'), 'bash target/quiet.sh\n');
  const MOVED = [
    ['a relative script path', `cd ${at} && bash target/quiet.sh`],
    ['an absolute script path', `cd ${at} && bash ${at}/target/quiet.sh`],
    ['a quoted cd target and a semicolon', `cd "${at}"; bash target/quiet.sh`],
    ['two cds in a row', `cd ${at} && cd target && bash quiet.sh`],
    ['a script that runs another script', `cd ${at} && bash target/outer.sh`],
  ];
  for (const [name, command] of MOVED) {
    const result = from(command);
    check(`after a cd, a script that writes nothing passes: ${name}`, result.status === 0, result.stderr.slice(0, 200));
  }
  const written = from(`cd ${at} && bash target/merge_built.sh`);
  check('after a cd, a script that writes a source file is refused for that write', written.status === 2 && /src\/a\.cpp/.test(written.stderr), written.stderr.slice(0, 200));
  const STILL = [
    ['a cd to a missing folder, quiet script', `cd ${at}/gone && bash target/quiet.sh`],
    ['a cd to a missing folder, writing script', `cd ${at}/gone; bash ${at}/target/merge_built.sh`],
    ['a cd that redirects over the script', `cd ${at} > ${at}/target/quiet.sh && bash ${at}/target/quiet.sh`],
    ['a cd target a variable supplies', `cd $X && bash ${at}/target/quiet.sh`],
    ['a copy over the script after the cd', `cd ${at} && cp src/a.cpp target/quiet.sh && bash target/quiet.sh`],
    ['a cd in a subshell', `(cd ${at}/target); bash ${at}/target/quiet.sh`],
    ['a cd that an earlier command may skip', `false && cd ${at}; bash ${at}/target/quiet.sh`],
    ['a cd in a pipe', `cd ${at} | cat; bash ${at}/target/quiet.sh`],
    ['a cd in a branch', `if false; then\ncd ${at}\nfi\nbash ${at}/target/quiet.sh`],
    ['a cd a failure skips', `cd ${at} || bash ${at}/target/quiet.sh`],
  ];
  for (const [name, command] of STILL) check(`still refused: ${name}`, from(command).status === 2, command);
  // A shell that does not split at `&&` keeps the cd and the copy in one segment: only a segment that is the cd alone is exempt.
  for (const shell of ['bash', 'powershell', '']) {
    const joined = `cd ${at} && cp src/a.cpp target/quiet.sh; bash target/quiet.sh`;
    const found = shellSourceWrites(joined, { shell }).filter((h) => !h.outsideTo);
    check(`still refused: a copy joined to the opening cd (shell '${shell}')`, found.length > 0, joined);
  }
  rmSync(home, { recursive: true, force: true });
  rmSync(elsewhere, { recursive: true, force: true });
  rmSync(scratch, { recursive: true, force: true });
} finally {
  rmSync(repo, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-shell-script: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
