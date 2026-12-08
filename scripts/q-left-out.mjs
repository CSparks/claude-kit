// q-left-out.mjs — the note an empty `q code` / `q file` answer carries about what the index leaves out of the repo on
// purpose: the text file types it does not read and the files over its size cap (KIT-T1833), so "no results" never hides a
// file the index never saw. Skipped for an answer that names another tree (--dir, --repo, --project, an absolute path).
//
//   leftOutHint(args, root) -> [{ loc: '', text }] or []

import { leftOut } from './code-index-source.mjs';
import { isAbsolutePath } from './q-code-target.mjs';

const TYPES_SHOWN = 6;
const TOO_LARGE_SHOWN = 3;

export function leftOutHint(args, root) {
  if (['--dir', '--repo', '--project'].some((f) => args.includes(f)) || args.some((a) => isAbsolutePath(a))) return [];
  let out;
  try { out = leftOut(root); } catch { return []; }
  const parts = [];
  if (out.types.length) parts.push(`text files the index skips: ${out.types.slice(0, TYPES_SHOWN).map(([ext, n]) => `${ext} (${n})`).join(', ')}${out.types.length > TYPES_SHOWN ? ', …' : ''}`);
  if (out.tooLarge.length) parts.push(`files over the size cap: ${out.tooLarge.length} (${out.tooLarge.slice(0, TOO_LARGE_SHOWN).join(', ')}${out.tooLarge.length > TOO_LARGE_SHOWN ? ', …' : ''})`);
  return parts.length ? [{ loc: '', text: `NOT searched: ${parts.join('; ')}; search one with --path <file> (q reads it on demand)` }] : [];
}
