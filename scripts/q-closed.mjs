// q-closed.mjs — a clean-room search (KIT-T2440): `--clean-room` on q code|sym|file|lines keeps the files a project
// declares closed (`closed_paths` in .ai/config.yml) out of the answer. Paths are compared absolute and resolved.
//
//   openRoom(roots) -> { refusal } | { closes(abs), refuse(abs…), note }
//     roots: the checkouts whose lists apply; their entries add up. No entry anywhere is a refusal.
//     refuse(...paths): the refusal row when a named target is closed, else null.

import { realpathSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { closedPaths } from '../hooks/lib/config.mjs';
import { globToRegExp } from '../hooks/lib/exclusions.mjs';

const GLOB = /[*?]/;
const row = (text) => ({ loc: '', text });
// A refusal is the whole answer: `stopped` keeps the no-hits advice off it.
const refused = (text) => ({ ...row(text), stopped: true });

// The path with its existing part resolved (links, 8.3 names), forward-slashed, case-folded where the disk ignores case.
function canonical(path) {
  let at = resolve(path);
  const tail = [];
  for (;;) {
    try { at = join(realpathSync.native(at), ...tail); break; } catch {
      if (dirname(at) === at) { at = join(at, ...tail); break; }
      tail.unshift(basename(at));
      at = dirname(at);
    }
  }
  const posix = at.replace(/\\/g, '/').replace(/\/+$/, '');
  return process.platform === 'win32' ? posix.toLowerCase() : posix;
}

// An entry closes the path it names and everything under it.
export function entryTest(entry) {
  const glob = GLOB.test(entry) ? globToRegExp(process.platform === 'win32' ? entry.toLowerCase() : entry) : null;
  return (path) => {
    for (let at = path; at; at = at.slice(0, Math.max(0, at.lastIndexOf('/')))) {
      // globToRegExp drops a pattern's leading slash, so the path is matched without its own.
      if (glob ? glob.test(at.replace(/^\//, '')) : at === entry) return true;
    }
    return false;
  };
}

export function openRoom(roots) {
  const declared = [...new Set(roots.filter(Boolean))].flatMap((root) => closedPaths(root).map((entry) => ({ entry, root })));
  if (!declared.length) return { refusal: refused('clean room: refused. This project declares no closed_paths in .ai/config.yml, so nothing was searched.') };
  const tests = declared.map(({ entry, root }) => entryTest(canonical(resolve(canonical(root), entry))));
  const names = [...new Set(declared.map((d) => d.entry))].join(', ');
  const closes = (abs) => { const path = canonical(abs); return tests.some((t) => t(path)); };
  return {
    closes,
    refuse: (...paths) => (paths.some(closes) ? refused(`clean room: refused. That target is in closed_paths (${names}); nothing was read back.`) : null),
    note: row(`clean room: closed paths left out of this answer (${names}), so no hit is no proof they hold none.`),
  };
}
