// framework-drift/unfinished.mjs — framework work a session made and has not landed (KIT-D203): a framework file the session
// wrote that is still uncommitted and whose latest write is not on origin/main (landed.mjs), or any local commit not on
// origin/main in a checkout the session wrote into.
//
//   unfinishedFrameworkWork({ written, checkouts, read }) -> [{ framework, path, uncommitted: [relative path], unpushed: n }]
//     written    the session's written paths (session-writes.mjs); checkouts: frameworkCheckouts(); read: readDrift
//     only a registered checkout is read (KIT-T2037); work in a folder found only by its name is not judged
//   unfinishedLines(list) -> the lines that name them and the way to land them

import { join } from 'node:path';
import { frameworkCheckouts } from './discover.mjs';
import { writeLanded } from './landed.mjs';
import { normalPath } from './session-writes.mjs';
import { readDrift } from './state.mjs';

const SHOWN_FILES = 5;

export function unfinishedFrameworkWork({ written, checkouts = frameworkCheckouts(), read = readDrift }) {
  const out = [];
  for (const { framework, path, registered } of checkouts) {
    if (registered !== true) continue;
    const prefix = `${normalPath(path)}/`;
    if (![...written.keys()].some((file) => file.startsWith(prefix))) continue;
    const drift = read(path);
    const held = (rel) => {
      const file = normalPath(join(path, rel));
      return written.has(file) && !writeLanded(path, rel, written.get?.(file));
    };
    const uncommitted = [...drift.trackedEdits, ...drift.untracked].filter(held);
    if (uncommitted.length || drift.localCommits.length) out.push({ framework, path, uncommitted, unpushed: drift.localCommits.length });
  }
  return out;
}

export function unfinishedLines(list) {
  return list.flatMap(({ framework, path, uncommitted, unpushed }) => {
    const shown = uncommitted.slice(0, SHOWN_FILES).join(', ');
    const more = uncommitted.length > SHOWN_FILES ? ` +${uncommitted.length - SHOWN_FILES} more` : '';
    return [
      `  ${path.replace(/\\/g, '/')} (${framework})`,
      ...(uncommitted.length ? [`    uncommitted, written this session: ${shown}${more}`] : []),
      ...(unpushed ? [`    ${unpushed} local commit${unpushed === 1 ? '' : 's'} not on origin/main`] : []),
    ];
  });
}
