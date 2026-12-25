// signed-not-built.mjs — tickets a decision signed that are not built (KIT-T1820), listed at session start so signed work is never
// lost behind ticket text written before the signing. A notice only: it names the tickets and starts nothing (KIT-D132).
// A ticket is signed when its frontmatter carries `signed_by:` (t decide --signs, t sign: scripts/t-sign.mjs); it is built once its status is
// review or done, or it is superseded. Every other status (todo, doing, a paused or blocked one) stays listed.
//
//   signedNotBuilt(root) -> [{ id, status, title, signedBy }]   by id
//   signedNotBuiltLines(items) -> the orient block, [] when nothing waits
//   signedNotBuiltSection({ out, root })   pushes the block; best-effort

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathKey, statCached, statMarkdownFiles } from '../../../lib/stat-cache.mjs';

const SHOWN = 6;
const FRONT = /^---\r?\n([\s\S]*?)\r?\n---/;
const BUILT = /^(?:review|done|superseded)$/i;

export const SIGNED_HEADER = '--- SIGNED, NOT BUILT (tickets a decision signed; a notice, not an instruction: raise them, build nothing unasked) ---';

const keyOf = (front, key) => (front.match(new RegExp(`^${key}:[ \\t]*(.*)$`, 'm')) || [])[1]?.trim() || '';

function readSigned(abs) {
  try {
    const front = (readFileSync(abs, 'utf8').match(FRONT) || [])[1] || '';
    return { id: keyOf(front, 'id'), status: keyOf(front, 'status'), title: keyOf(front, 'title'), signedBy: keyOf(front, 'signed_by') };
  } catch {
    return { id: '', status: '', title: '', signedBy: '' };
  }
}

export function signedNotBuilt(root) {
  const dir = join(root, '.ai', 'tickets');
  const files = statMarkdownFiles(dir, (name) => /^(README|_TEMPLATE|INDEX)/i.test(name));
  return statCached(`signed-meta-${pathKey(dir)}`, files, readSigned)
    .filter((t) => t.id && t.signedBy && !BUILT.test(t.status))
    .sort((a, b) => a.id.localeCompare(b.id, undefined, { numeric: true }));
}

export function signedNotBuiltLines(items) {
  if (!items.length) return [];
  return [
    SIGNED_HEADER,
    ...items.slice(0, SHOWN).map((t) => `  ${t.id} [${t.status || 'no status'}] ${t.title} — signed by ${t.signedBy}`),
    ...(items.length > SHOWN ? [`  +${items.length - SHOWN} more`] : []),
    '',
  ];
}

export function signedNotBuiltSection({ out, root }) {
  try {
    out.push(...signedNotBuiltLines(signedNotBuilt(root)));
  } catch {
    /* orientation proceeds without the block */
  }
}
