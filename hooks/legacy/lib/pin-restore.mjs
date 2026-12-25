// pin-restore.mjs — a commit that moves a submodule pointer and adds back an input binding the framework range removed
// is held while a standing decision of the game names that input (KIT-T1979).
//
//   pinRestoreProblems({ root, pins, files, message, fromWorktree }) -> [{ binding, decisions: [{ id, title }] }], empty when
//        nothing is restored, no decision names it, or `message` carries [restore-checked: <listed decision id> <why>]
//   pinRestoreMessage(problems, footer) -> the block message

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { git } from '../../lib/exec.mjs';
import { stagedPin, treePin, worktreePin } from './gitlinks.mjs';

const BINDING = /\b(?:KeyCode|GamepadButton|MouseButton)::(?<input>\w+)/g;
const BINDING_GREP = '(KeyCode|GamepadButton|MouseButton)::';
const TAG = /\[restore-checked:(?<body>[^\]]*)\]/gi;
const SHOWN = 6;

// Net occurrences of each binding in a unified diff: added lines count up, removed lines down.
function bindingDelta(diff, delta = new Map()) {
  for (const line of String(diff).split('\n')) {
    if (/^(\+\+\+|---) /.test(line) || !/^[+-]/.test(line)) continue;
    const step = line.startsWith('+') ? 1 : -1;
    for (const m of line.matchAll(BINDING)) delta.set(m[0], (delta.get(m[0]) || 0) + step);
  }
  return delta;
}

function addedByGame(root, files, fromWorktree) {
  const worktree = files.filter(fromWorktree);
  const staged = files.filter((f) => !fromWorktree(f));
  const delta = new Map();
  if (worktree.length) bindingDelta(git(['diff', '-U0', 'HEAD', '--', ...worktree], root), delta);
  if (staged.length) bindingDelta(git(['diff', '--cached', '-U0', '--', ...staged], root), delta);
  return [...delta].filter(([, n]) => n > 0).map(([binding]) => binding);
}

function removedByFramework(root, pins, fromWorktree) {
  const removed = new Set();
  for (const path of pins) {
    const previous = treePin(root, 'HEAD', path);
    const recorded = (fromWorktree(path) && worktreePin(root, path)) || stagedPin(root, path);
    if (!previous || !recorded || previous === recorded) continue;
    const diff = git(['diff', '-U0', '-G', BINDING_GREP, previous, recorded], join(root, path));
    for (const line of diff.split('\n')) {
      if (!line.startsWith('-') || line.startsWith('--- ')) continue;
      for (const m of line.matchAll(BINDING)) removed.add(m[0]);
    }
  }
  return removed;
}

function standingDecisions(root) {
  const dir = join(root, '.ai', 'decisions');
  let names = [];
  try { names = readdirSync(dir).filter((n) => n.endsWith('.md')); } catch { return []; }
  return names.flatMap((name) => {
    const text = readFileSync(join(dir, name), 'utf8');
    const id = /^id:\s*(?<id>\S+)/m.exec(text)?.groups.id;
    if (!id || /^status:\s*superseded/m.test(text) || /^superseded_by:[ \t]*[^\s#]/m.test(text)) return [];
    return [{ id, title: /^title:[ \t]*(?<title>.*)$/m.exec(text)?.groups.title || '', text }];
  });
}

export function pinRestoreProblems({ root, pins, files, message, fromWorktree }) {
  if (!pins.length || !files.length) return [];
  const added = addedByGame(root, files, fromWorktree);
  if (!added.length) return [];
  const removed = removedByFramework(root, pins, fromWorktree);
  const restored = added.filter((b) => removed.has(b));
  if (!restored.length) return [];
  const tags = [...String(message || '').matchAll(TAG)].map((m) => m.groups.body);
  const decisions = standingDecisions(root);
  return restored.flatMap((binding) => {
    const input = binding.slice(binding.lastIndexOf(':') + 1);
    const named = decisions.filter((d) => new RegExp(`\\b${input}\\b`).test(d.text));
    if (!named.length || named.some((d) => tags.some((t) => t.includes(d.id)))) return [];
    return [{ binding, decisions: named.map(({ id, title }) => ({ id, title })) }];
  });
}

export function pinRestoreMessage(problems, footer) {
  return [
    '',
    'BLOCKED: this pin bump adds back an input binding the framework removed, and this game has recorded decisions about that input (KIT-T1979).',
    '',
    ...problems.flatMap((p) => [
      `  ${p.binding}`,
      ...p.decisions.slice(0, SHOWN).map((d) => `    q show ${d.id}   ${d.title}`),
      ...(p.decisions.length > SHOWN ? [`    and ${p.decisions.length - SHOWN} more`] : []),
    ]),
    '',
    'A removed framework default is not restored in a game to keep an upgrade behaviour-neutral. Read each decision:',
    '  - it rules the binding out, or says nothing for keeping it: take the binding out of this commit;',
    '  - it says the game keeps the binding: add [restore-checked: <that decision id> <its words that allow it>] to the message;',
    '  - unclear: leave it out and name it in your report, so the coordinator asks the maintainer.',
    '',
    footer,
  ].join('\n');
}
