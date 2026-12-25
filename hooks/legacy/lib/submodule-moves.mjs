// submodule-moves.mjs — the submodules whose pointer a shell call of this session moved (KIT-T961).
//
//   snapshotSubmodulePins(call)   PreToolUse: records the HEAD of each submodule the command's git calls act in
//   movedSubmodulePins(call)      PostToolUse: the roots of those submodules whose HEAD differs now
//   call = { command, shell, cwd, session, key }  (key = the tool call id, shared by Pre and Post)
//
// A call counts when it is a checkout, switch, pull, merge or reset run in a submodule, or `git submodule update` run
// in its superproject. Only a real HEAD change is reported, so a `checkout -- file` or a pull with nothing new credits nothing.
// Records are appended to a machine-local record slot of the superproject, so parallel calls never overwrite each other.

import { resolve } from 'node:path';
import { gitCalls } from '../../lib/git-calls.mjs';
import { appendTurnRecord, readTurnRecords } from '../../lib/turn-state.mjs';
import { adopted, gitRoot } from '../../lib/paths.mjs';
import { git } from '../../lib/exec.mjs';
import { isDirectory } from '../../lib/shell-cwd.mjs';

const MOVING = new Set(['checkout', 'switch', 'pull', 'merge', 'reset']);
const SUBMODULE = 'submodule';
const UPDATE = 'update';
const GIT_WORD = /\bgit(?:\.exe)?\b/i;
const MOVING_WORD = /\b(?:checkout|switch|pull|merge|reset|submodule)\b/i;
const STATUS_PATH = /^[ +\-U]?\S+\s+(\S+)/;
const slotOf = (session) => `subpins-${String(session).replace(/[^A-Za-z0-9_-]/g, '_')}`;

function submodulePathsOf(call) {
  const named = call.args.slice(1).filter((word) => !word.startsWith('-'));
  const listed = named.length
    ? named
    : git(['submodule', 'status'], call.dir).split('\n').map((line) => STATUS_PATH.exec(line)?.[1]).filter(Boolean);
  return listed.map((path) => resolve(call.dir, path)).filter(isDirectory);
}

function actingDirs(call) {
  if (MOVING.has(call.sub)) return [call.dir];
  if (call.sub === SUBMODULE && call.args[0] === UPDATE) return submodulePathsOf(call);
  return [];
}

// [{ subRoot, superRoot }] of the adopted superprojects the command moves a submodule pointer of, each submodule once.
function targetsOf({ command, shell, cwd }) {
  if (!GIT_WORD.test(command) || !MOVING_WORD.test(command)) return [];
  const found = new Map();
  for (const call of gitCalls(command, { shell, cwd })) {
    for (const dir of actingDirs(call)) {
      const subRoot = gitRoot(dir);
      const superRoot = subRoot ? git(['rev-parse', '--show-superproject-working-tree'], subRoot).trim() : '';
      if (superRoot && adopted(superRoot)) found.set(subRoot, { subRoot, superRoot });
    }
  }
  return [...found.values()];
}

const headOf = (subRoot) => git(['rev-parse', 'HEAD'], subRoot).trim();

export function snapshotSubmodulePins(call) {
  for (const { subRoot, superRoot } of targetsOf(call)) {
    appendTurnRecord(superRoot, slotOf(call.session), { k: call.key, r: subRoot, h: headOf(subRoot) });
  }
}

export function movedSubmodulePins(call) {
  return targetsOf(call).filter(({ subRoot, superRoot }) => {
    const before = readTurnRecords(superRoot, slotOf(call.session)).filter((r) => r.k === call.key && r.r === subRoot).pop();
    return before !== undefined && before.h !== headOf(subRoot);
  }).map(({ subRoot }) => subRoot);
}
