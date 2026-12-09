// shared-file-evidence — when a file named in an open bug's text is evidence that a landing touches that bug (KIT-T1862).
// A bug text that names a file shared by many tickets says nothing about which of them a change to that file concerns.
//
//   hubTester(root)          -> (path) => true when the file's recent history cites HUB_TICKETS or more distinct tickets
//   ownPaths(root, id)       -> Set of the files changed by the commits that cite the bug's id (empty: it has no landed work)
//   textMentionReaches(p, own, isHub) -> true when a bug-text mention of file p still counts:
//                              never for a hub file; for a bug that has landed work, only for a file that work changed
//
// A listed `files:` entry and a changed `Name::member` are stronger evidence and never pass through here.

import { git } from './exec.mjs';

export const HUB_TICKETS = 8;
const HISTORY_SCAN = 200;
const TICKET_ID = /(?<![\w-])[A-Za-z][A-Za-z0-9]*-[DT]\d+(?![\w-])/g;
const COMMIT_START = '\x1e';
const MESSAGE_END = '\x1f';

export function hubTester(root) {
  const memo = new Map();
  return (path) => {
    if (!memo.has(path)) {
      const messages = git(['-C', root, 'log', `--max-count=${HISTORY_SCAN}`, `--format=%B${COMMIT_START}`, '--', path]);
      memo.set(path, new Set(messages.match(TICKET_ID) || []).size >= HUB_TICKETS);
    }
    return memo.get(path);
  };
}

export function ownPaths(root, id) {
  const cites = new RegExp(String.raw`(?<![\w-])${id}(?![\w-])`);
  const own = new Set();
  const log = git(['-C', root, 'log', '--fixed-strings', `--grep=${id}`, '--name-only', `--format=${COMMIT_START}%B${MESSAGE_END}`]);
  for (const chunk of log.split(COMMIT_START)) {
    const [message, names = ''] = chunk.split(MESSAGE_END);
    if (!cites.test(message)) continue;
    for (const name of names.split('\n')) if (name.trim()) own.add(name.trim());
  }
  return own;
}

export const textMentionReaches = (path, own, isHub) => !isHub(path) && (own.size === 0 || own.has(path));
