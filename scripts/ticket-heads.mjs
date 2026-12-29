// ticket-heads.mjs — the frontmatter of every ticket file in a folder, read once per change.
//
// The board rebuild's passes (dedup, supersede reconcile, the views) need only frontmatter; a
// file whose time and size stand is answered from the stat-keyed cache without being opened.

import { readFileSync } from 'node:fs';
import { pathKey, statCached, statMarkdownFiles } from '../hooks/lib/stat-cache.mjs';
import { splitFrontmatter } from './frontmatter.mjs';

const SKIP = new Set(['_TEMPLATE.md', 'INDEX.md']);

const blockOf = (path) => splitFrontmatter(readFileSync(path, 'utf8'))?.fm ?? null;

/** [{ path, name, fm }] in folder order; `fm` is null for a file with no frontmatter. [] without the folder. */
export function ticketHeads(dir) {
  const files = statMarkdownFiles(dir, (name) => SKIP.has(name));
  const blocks = statCached(`ticket-blocks-${pathKey(dir)}`, files, blockOf);
  return files.map(({ path, name }, i) => ({ path, name, fm: blocks[i] }));
}
