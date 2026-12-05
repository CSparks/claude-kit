// t/files.mjs — `t files <id> <path...> [--add | --remove]`: the source files a ticket names, in its `files:` frontmatter list
// (KIT-T1763). The land-alert open-bug check reads that list (KIT-T1759). Written through the ticket-file helpers like every
// other t verb, with a History line that counts the paths and never names them (a named path would keep matching the
// open-bug check after `--remove`).
//
//   setFiles(root, id, paths, mode) -> { id, files: [path], mode }
//     mode 'set'     the list becomes exactly `paths`
//          'add'     `paths` join the list, each once
//          'remove'  `paths` leave the list; one the list does not hold throws

import { writeFileSync } from 'node:fs';
import { listField } from '../frontmatter.mjs';
import { appendUnderSection, stamp } from '../md-body.mjs';
import { findTicket, setField } from './ticket-file.mjs';

export const FILES_MODES = ['set', 'add', 'remove'];

const unique = (list) => [...new Set(list)];

function checked(paths) {
  const clean = unique(paths.map((p) => String(p).trim().replace(/\\/g, '/')).filter(Boolean));
  if (!clean.length) throw new Error('t files: name at least one path');
  const bad = clean.find((p) => /[,\[\]]/.test(p));
  if (bad) throw new Error(`t files: '${bad}' holds a comma or bracket, which the list cannot carry`);
  return clean;
}

export function setFiles(root, id, paths, mode = 'set') {
  if (!FILES_MODES.includes(mode)) throw new Error(`t files: unknown mode '${mode}'`);
  const t = findTicket(root, id);
  if (!t.parts) throw new Error(`${id}: no frontmatter block`);
  const named = checked(paths);
  const held = listField(t.parts.fm, 'files');
  const missing = mode === 'remove' ? named.find((p) => !held.includes(p)) : '';
  if (missing) throw new Error(`t files: ${id} does not list ${missing}`);
  const files = mode === 'set' ? named : mode === 'add' ? unique([...held, ...named]) : held.filter((p) => !named.includes(p));
  const fm = setField(t.parts.fm, 'files', `[${files.join(', ')}]`);
  const note = `- [${stamp()}] (files) ${mode} ${named.length} path${named.length === 1 ? '' : 's'}, list now ${files.length}`;
  writeFileSync(t.path, t.parts.open + fm + t.parts.close + appendUnderSection(t.parts.rest, 'History', note));
  return { id, files, mode };
}
