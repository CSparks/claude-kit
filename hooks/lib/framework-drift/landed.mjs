// framework-drift/landed.mjs — whether a session's latest write of a framework file is on the framework's main (KIT-T2167).
//
//   writeLanded(checkout, relative, write) -> true when a commit on origin/main that changed the file, authored at or after the
//     write, holds the written text. A write with no time or no text is never proven landed.
//
// Author dates survive a rebase and an amend, so a commit older than the write never counts for it; the text keeps a later
// commit made without the write from counting.

import { safeGit } from './safe-git.mjs';

const MS_PER_SECOND = 1000;
const COMMITS_READ = 20;

const unixLines = (text) => text.replace(/\r\n/g, '\n');

export function writeLanded(checkout, relative, write) {
  if (!write?.atMs || !write.text) return false;
  const since = Math.floor(write.atMs / MS_PER_SECOND);
  const git = (...args) => safeGit(['--no-optional-locks', '-C', checkout, ...args]);
  const commits = git('log', `--max-count=${COMMITS_READ}`, '--format=%H %at', 'origin/main', '--', relative).split('\n').filter(Boolean);
  const wanted = unixLines(write.text);
  return commits.some((row) => {
    const [sha, at] = row.split(' ');
    return Number(at) >= since && unixLines(git('cat-file', 'blob', `${sha}:${relative}`)).includes(wanted);
  });
}
