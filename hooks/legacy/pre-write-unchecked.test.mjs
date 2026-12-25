// An Edit or Write whose pre-write was ended at its time limit is not refused, and is judged at commit before it can be
// committed: a later Edit, Write or confirmation releases nothing, and only the lines the commit adds are judged (KIT-T2247).
// The limit is forced with a copy of the launcher beside a pre-write that hangs, so no hook here ever crashes for real.
// Run: node hooks/pre-write-unchecked.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { LEGACY_HOOKS, hookFile } from './lib/hook-file.mjs';
import { ENV, HOOKS, cleanup, reporter, tmpDir } from '../test-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = tmpDir('unchecked-state-');
process.env.CLAUDE_KIT_HOLDERS_DIR = tmpDir('unchecked-holders-');
const env = { ...ENV, CLAUDE_KIT_TURN_STATE: process.env.CLAUDE_KIT_TURN_STATE, CLAUDE_KIT_HOLDERS_DIR: process.env.CLAUDE_KIT_HOLDERS_DIR, CLAUDE_KIT_BUG_STORE: tmpDir('unchecked-bugs-') };

const { ok, done } = reporter('pre-write-unchecked');
const LIMIT_MS = 2000;
const RELATIVE_IMPORT = /^(?:import|export)\s[^'"]*['"](\.{1,2}\/[^'"]+)['"]/gm;

// The launcher with every module it loads, and a pre-write that never returns.
function hungLauncher() {
  const dir = join(tmpDir('unchecked-launcher-'), 'hooks', 'legacy');
  const pending = ['compat-run.mjs', 'compat-core.mjs', 'lib/unchecked-writes.mjs'];
  const copied = new Set();
  while (pending.length) {
    const rel = pending.pop();
    if (copied.has(rel)) continue;
    copied.add(rel);
    mkdirSync(dirname(join(dir, rel)), { recursive: true });
    copyFileSync(join(LEGACY_HOOKS, rel), join(dir, rel));
    for (const [, spec] of readFileSync(join(LEGACY_HOOKS, rel), 'utf8').matchAll(RELATIVE_IMPORT)) {
      pending.push(relative(LEGACY_HOOKS, resolve(dirname(join(LEGACY_HOOKS, rel)), spec)).replace(/\\/g, '/'));
    }
  }
  writeFileSync(join(dir, '..', 'pre-write.mjs'), 'setInterval(() => {}, 1000);\n');
  return dir;
}

const launcher = hungLauncher();
const run = (script, cwd, input, extra = {}) => spawnSync(process.execPath, [script], { cwd, encoding: 'utf8', env: { ...env, ...extra }, input: JSON.stringify({ session_id: 'S1', cwd, ...input }) });
const git = (tree, ...args) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', ...args], { cwd: tree, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });

const BASE = 'export const first = 1;\nexport const second = 1;\n';
function fixture() {
  const tree = tmpDir('unchecked-repo-');
  git(tree, 'init', '-q');
  mkdirSync(join(tree, '.ai'));
  writeFileSync(join(tree, 'a.js'), BASE);
  git(tree, 'add', '-A');
  git(tree, 'commit', '-qm', 'init');
  return tree;
}

const MARKED = `// ${'TO'}${'DO'} later`;
// Built from parts so this file holds no narrating comment of its own.
const narrating = (count) => ['// We used', `to hold ${count}.`].join(' ');
const writeCall =(tree, rel, content) => ({ tool_name: 'Write', tool_input: { file_path: join(tree, rel), content } });
const editCall = (tree, rel, from, to) => ({ tool_name: 'Edit', tool_input: { file_path: join(tree, rel), old_string: from, new_string: to } });

// The tool's own order: PreToolUse, the write lands, PostToolUse records it.
function toolCall(tree, call, { ended = false } = {}) {
  const pre = ended
    ? spawnSync(process.execPath, [join(launcher, 'compat-run.mjs'), 'pre-write.mjs'], { cwd: tree, encoding: 'utf8', env: { ...env, CLAUDE_KIT_HOOK_LIMIT_MS: String(LIMIT_MS) }, input: JSON.stringify({ session_id: 'S1', cwd: tree, ...call }) })
    : run(join(HOOKS, 'pre-write.mjs'), tree, call);
  if (pre.status === 0) {
    const { file_path: file, content, old_string: from, new_string: to } = call.tool_input;
    writeFileSync(file, content ?? readFileSync(file, 'utf8').replace(from, to));
    run(hookFile('tool-write-record.mjs'), tree, { ...call, hook_event_name: 'PostToolUse', tool_response: {} });
  }
  return pre;
}

function commit(tree, rel) {
  git(tree, 'add', rel);
  const r = run(hookFile('commit-gate.mjs'), tree, { tool_name: 'Bash', tool_input: { command: `git -C ${tree} commit -m "implements KIT-T2247"` } });
  return r.status === 0 ? 'passed' : (r.status === 2 && /KIT-T2247/.test(r.stderr) && r.stderr.includes(rel) ? 'held' : `${r.status} ${r.stderr}`);
}

try {
  {
    const tree = fixture();
    const pre = toolCall(tree, writeCall(tree, 'new.js', `${MARKED}\n`), { ended: true });
    ok('an ended pre-write does not refuse the write', pre.status === 0, `${pre.status} ${pre.stderr}`);
    ok('and says the file is recorded unchecked', /failing open/.test(pre.stderr) && /new\.js is recorded unchecked/.test(pre.stderr), pre.stderr);
    const first = commit(tree, 'new.js');
    ok('the commit is held, naming the file', first === 'held', first);
    const again = commit(tree, 'new.js');
    ok('and held again: a refused judgement clears nothing', again === 'held', again);
    toolCall(tree, writeCall(tree, 'new.js', 'export const fixed = 1;\n'));
    const fixed = commit(tree, 'new.js');
    ok('after the file is fixed the commit passes', fixed === 'passed', fixed);
  }
  {
    const tree = fixture();
    toolCall(tree, editCall(tree, 'a.js', 'export const first = 1;', `${MARKED}\nexport const first = 1;`), { ended: true });
    const later = toolCall(tree, editCall(tree, 'a.js', 'second = 1', 'second = 2'));
    ok('control: a later Edit elsewhere in the file is judged on its own and passes', later.status === 0, later.stderr);
    const held = commit(tree, 'a.js');
    ok('a later passing Edit releases nothing: the ended Edit is still judged', held === 'held', held);
  }
  {
    const tree = fixture();
    writeFileSync(join(tree, 'old.js'), `${MARKED}\nexport const one = 1;\n`);
    git(tree, 'add', 'old.js');
    git(tree, 'commit', '-qm', 'old');
    toolCall(tree, editCall(tree, 'old.js', 'one = 1', 'one = 2'), { ended: true });
    const passed = commit(tree, 'old.js');
    ok('only the added lines are judged: a fault already committed does not hold the file', passed === 'passed', passed);
  }
  {
    const tree = fixture();
    const long = 'export const x = 1;\n'.repeat(700);
    toolCall(tree, writeCall(tree, 'long.js', long), { ended: true });
    const held = commit(tree, 'long.js');
    ok('the file length is judged against what HEAD holds', held === 'held', held);
  }
  // The checks keyed on a file being new still judge it, though it is on disk by the commit.
  {
    const tree = fixture();
    writeFileSync(join(tree, 'Cargo.toml'), '[workspace]\nmembers = ["world/*"]\n');
    mkdirSync(join(tree, 'world', 'hills', 'src'), { recursive: true });
    toolCall(tree, writeCall(tree, 'world/hills/src/lib.rs', 'pub struct Hill;\n'), { ended: true });
    toolCall(tree, editCall(tree, 'world/hills/src/lib.rs', 'Hill', 'Ridge'), { ended: true });
    const held = commit(tree, 'world/hills/src/lib.rs');
    ok('a first file in a member folder with no manifest is held, also after a later ended Edit', held === 'held', held);
  }
  {
    const tree = fixture();
    mkdirSync(join(tree, '.ai', 'inbox'));
    writeFileSync(join(tree, '.ai', 'config.yml'), 'ids:\n  key: "K"\n');
    toolCall(tree, writeCall(tree, '.ai/inbox/by-hand.md', 'a note\n'), { ended: true });
    const held = commit(tree, '.ai/inbox/by-hand.md');
    ok('a hand-created store item is held', held === 'held', held);
  }
  {
    const tree = fixture();
    writeFileSync(join(tree, 'told.js'), `${narrating('two')}\nexport const one = 1;\n${'export const pad = 1;\n'.repeat(20)}export const last = 1;\n`);
    git(tree, 'add', 'told.js');
    git(tree, 'commit', '-qm', 'told');
    toolCall(tree, editCall(tree, 'told.js', 'last = 1', 'last = 2'), { ended: true });
    const passed = commit(tree, 'told.js');
    ok('an old narrating comment far from the ended Edit does not hold the file', passed === 'passed', passed);
    toolCall(tree, editCall(tree, 'told.js', 'export const last', `${narrating('three')}\nexport const last`), { ended: true });
    const held = commit(tree, 'told.js');
    ok('a narrating comment the ended Edit adds does', held === 'held', held);
  }
  {
    const tree = fixture();
    toolCall(tree, writeCall(tree, 'gone.js', `${MARKED}\n`), { ended: true });
    rmSync(join(tree, 'gone.js'));
    toolCall(tree, editCall(tree, 'a.js', 'second = 1', 'second = 2'));
    commit(tree, 'a.js');
    toolCall(tree, writeCall(tree, 'gone.js', 'export const back = 1;\n'));
    writeFileSync(join(tree, 'gone.js'), `${MARKED}\n`);
    const passed = commit(tree, 'gone.js');
    ok('deleting a held file ends its record', passed === 'passed', passed);
  }
  // commit-gate itself ended: the file is committed with no judgement, and the next commit judges it.
  for (const [rel, from] of [['slipped.js', ''], ['a.js', 'second = 1;']]) {
    const tree = fixture();
    const call = from ? editCall(tree, rel, from, `${from}\n${MARKED}`) : writeCall(tree, rel, `${MARKED}\nexport const first = 1;\n`);
    toolCall(tree, call, { ended: true });
    git(tree, 'add', rel);
    git(tree, 'commit', '-qm', 'unjudged');
    toolCall(tree, writeCall(tree, 'other.js', 'export const other = 1;\n'));
    git(tree, 'add', 'other.js');
    const unrelated = () => run(hookFile('commit-gate.mjs'), tree, { tool_name: 'Bash', tool_input: { command: `git -C ${tree} commit -m "implements KIT-T2254"` } });
    const kind = from ? 'held line' : 'held new file';
    for (const time of ['first', 'second']) {
      const next = unrelated();
      const told = next.stdout ? JSON.parse(next.stdout).hookSpecificOutput.additionalContext : '';
      const lines = told.split('\n');
      ok(`a ${kind} already committed lets the ${time} commit of another file through, with one line naming file, check and fix`,
        next.status === 0 && lines.length === 1 && told.includes(rel) && /fails .*todo-markers/.test(told) && /with Edit/.test(told), `${next.status} ${next.stdout} ${next.stderr}`);
    }
    toolCall(tree, editCall(tree, rel, 'first = 1', 'first = 3'));
    const own = commit(tree, rel);
    ok(`but a commit of that ${kind} is refused, a clean Edit elsewhere included`, own === 'held', own);
    const said = () => {
      const next = unrelated();
      return `${next.status} ${next.stdout.includes(rel) ? 'warned' : 'silent'}`;
    };
    git(tree, 'reset', '-q', '--', rel);
    toolCall(tree, writeCall(tree, rel, 'export const mended = 1;\n'));
    ok('a fix not yet committed quiets the other commits', said() === '0 silent', said());
    git(tree, 'checkout', '-q', '--', rel);
    ok('and undoing the fix brings the warning back: the record stayed open', said() === '0 warned', said());
    toolCall(tree, writeCall(tree, rel, 'export const mended = 1;\n'));
    const fixed = commit(tree, rel);
    ok('the commit of the fixed file passes', fixed === 'passed', fixed);
    git(tree, 'commit', '-qm', 'fixed');
    ok('and nothing is said afterwards', said() === '0 silent', said());  }
  {
    const tree = fixture();
    writeFileSync(join(tree, 'old.js'), `${MARKED}\nexport const one = 1;\n`);
    git(tree, 'add', 'old.js');
    git(tree, 'commit', '-qm', 'old');
    const branch = git(tree, 'symbolic-ref', 'HEAD').trim();
    const ref = join(tree, '.git', branch);
    const sha = readFileSync(ref, 'utf8');
    writeFileSync(ref, 'half a');
    toolCall(tree, editCall(tree, 'old.js', 'one = 1', 'one = 2'), { ended: true });
    writeFileSync(ref, sha);
    const passed = commit(tree, 'old.js');
    ok('HEAD unreadable at the record: still judged on the added lines only', passed === 'passed', passed);
  }
  {
    const tree = fixture();
    toolCall(tree, writeCall(tree, 'clean.js', 'export const clean = 1;\n'), { ended: true });
    const passed = commit(tree, 'clean.js');
    ok('a clean unchecked file commits', passed === 'passed', passed);
  }
} finally {
  cleanup();
}
done();
