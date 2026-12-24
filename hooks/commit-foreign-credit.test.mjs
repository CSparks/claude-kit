// A file one session's Write created is released from another session whose shell call only overlapped the write, though the
// write's pre-write was ended at its time limit and recorded no prediction (KIT-T2238). A change another session really
// made, through the shell or by both sessions, still refuses the commit.
// Run: node hooks/commit-foreign-credit.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, finish, gitTop, makeRepo } from './dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'cfc-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'cfc-holders-'));
const { beatHolder } = await import('./lib/checkout-holder.mjs');
const { sessionWrites } = await import('./turn-writes.mjs');
const { recordUnchecked } = await import('./lib/unchecked-writes.mjs');

const git = (tree, ...args) => execFileSync('git', ['-c', 'user.email=t@t', '-c', 'user.name=t', ...args], { cwd: tree, stdio: 'ignore' });
const hook = (name, tree, input) => spawnSync(process.execPath, [fileURLToPath(new URL(`./${name}`, import.meta.url))], { cwd: tree, encoding: 'utf8', input: JSON.stringify({ cwd: tree, ...input }) });
const text = (n) => `export const x = ${n};\n`;

function kitRepo() {
  const tree = makeRepo();
  writeFileSync(join(tree, 'package.json'), JSON.stringify({ name: 'claude-kit' }));
  writeFileSync(join(tree, 'old.js'), text(1));
  git(tree, 'add', '-A');
  git(tree, 'commit', '-qm', 'init');
  return tree;
}

// Session SA's shell call: whatever `during` changes lands inside its window.
function shellCall(tree, during) {
  const call = { session_id: 'SA', tool_name: 'Bash', tool_use_id: 'sa-call', tool_input: { command: 'q code x' } };
  beatHolder({ tree: gitTop(tree), session: 'SA', label: 'agent' });
  hook('shell-writes.mjs', tree, { ...call, hook_event_name: 'PreToolUse' });
  during();
  hook('shell-writes.mjs', tree, { ...call, hook_event_name: 'PostToolUse' });
}

const writeInput = (tree, rel, content) => ({ session_id: 'SB', tool_name: 'Write', tool_input: { file_path: join(tree, rel), content } });
const land = (tree, rel, content) => writeFileSync(join(tree, rel), content);
// The PostToolUse recorder of SB's Write; no pre-write ran to its end, so it is the only record of the content.
const recorded = (tree, rel, content, type) => hook('tool-write-record.mjs', tree,
  { ...writeInput(tree, rel, content), hook_event_name: 'PostToolUse', tool_response: { type } });

// SB's commit of `rel`: 'passed', 'foreign' when the other-session check named the file, else the refusal it got.
function commitBySb(tree, rel) {
  git(tree, 'add', rel);
  const run = hook('commit-gate.mjs', tree, { session_id: 'SB', tool_name: 'Bash', tool_input: { command: `git -C ${tree} commit -m "implements KIT-T2238"` } });
  if (run.status === 0) return 'passed';
  return /KIT-D155/.test(run.stderr) && run.stderr.includes(rel) ? 'foreign' : run.stderr;
}

const credited = (tree, rel) => String(sessionWrites(gitTop(tree), 'SA').has(rel));
const REFUSED = 'foreign';

{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'new.js', text(2)));
  expect('precondition: the overlapping call is credited while no record of the Write exists', credited(tree, 'new.js'), 'true');
  recorded(tree, 'new.js', text(2), 'create');
  expect('the creating session commits its file', commitBySb(tree, 'new.js'), 'passed');
}
{
  const tree = kitRepo();
  shellCall(tree, () => { land(tree, 'new.js', text(2)); land(tree, 'new.js', text(3)); });
  recorded(tree, 'new.js', text(2), 'create');
  expect('a change made between the Write and its late record is refused', commitBySb(tree, 'new.js'), REFUSED);
}
{
  const tree = kitRepo();
  beatHolder({ tree: gitTop(tree), session: 'SA', label: 'agent' });
  hook('pre-write.mjs', tree, { ...writeInput(tree, 'old.js', text(2)), session_id: 'SA' });
  land(tree, 'old.js', text(2));
  expect('a file the other session changed with its own Write is refused', commitBySb(tree, 'old.js'), REFUSED);
}
{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'old.js', text(2)));
  expect('a file the other session changed through the shell is refused', commitBySb(tree, 'old.js'), REFUSED);
}
{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'new.js', text(2)));
  expect('a new file the other session made through the shell is refused', commitBySb(tree, 'new.js'), REFUSED);
}
{
  const tree = kitRepo();
  land(tree, 'new.js', text(2));
  recorded(tree, 'new.js', text(2), 'create');
  shellCall(tree, () => land(tree, 'new.js', text(3)));
  expect('a created file the other session then changed through the shell is refused', commitBySb(tree, 'new.js'), REFUSED);
}
{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'old.js', text(2)));
  land(tree, 'old.js', text(3));
  recorded(tree, 'old.js', text(3), 'update');
  expect('a Write over the other session\'s edit, its pre-write ended, is refused', commitBySb(tree, 'old.js'), REFUSED);
}
{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'old.js', text(2)));
  const edit = { session_id: 'SB', tool_name: 'Edit', tool_input: { file_path: join(tree, 'old.js'), old_string: 'x = 2', new_string: 'x = 3' } };
  hook('pre-write.mjs', tree, edit);
  land(tree, 'old.js', text(3));
  hook('tool-write-record.mjs', tree, { ...edit, hook_event_name: 'PostToolUse', tool_response: {} });
  expect('a file both changed (an Edit on top of the other session\'s change) is refused', commitBySb(tree, 'old.js'), REFUSED);
}

// The launcher's record of an ended pre-write, made before the file changes, leaves the prediction a finished one would (KIT-T2247).
const editOf = (tree, from, to) => ({ session_id: 'SB', tool_name: 'Edit', tool_input: { file_path: join(tree, 'old.js'), old_string: from, new_string: to } });
{
  const tree = kitRepo();
  shellCall(tree, () => { recordUnchecked(editOf(tree, 'x = 1', 'x = 2')); land(tree, 'old.js', text(2)); });
  expect('an Edit of committed text whose pre-write was ended is not held for the overlapping session', commitBySb(tree, 'old.js'), 'passed');
}
{
  const tree = kitRepo();
  shellCall(tree, () => { recordUnchecked(writeInput(tree, 'old.js', text(2))); land(tree, 'old.js', text(2)); });
  expect('nor is a Write over an existing file', commitBySb(tree, 'old.js'), 'passed');
}
{
  const tree = kitRepo();
  shellCall(tree, () => land(tree, 'old.js', text(2)));
  recordUnchecked(editOf(tree, 'x = 2', 'x = 3'));
  land(tree, 'old.js', text(3));
  expect('an ended Edit on top of the other session\'s change is still refused', commitBySb(tree, 'old.js'), REFUSED);
}

finish();
