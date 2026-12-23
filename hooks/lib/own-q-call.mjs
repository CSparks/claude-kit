// own-q-call — whether a shell segment is a plain `node <path> ...` of this kit's own q script (KIT-T2181), so that its
// quoted search patterns are read as data.
//
//   ownQCall(segment, script, cwd) -> boolean
//     `segment` from its command word on, `script` the path node was given, resolved against `cwd`. True only for the
//     q script beside these hooks, with no node flag before it, no substitution and no redirect but `2>&1`.

import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { realPath } from './lands-outside-repo.mjs';
import { toPath } from './shell-segments.mjs';

const OWN_Q = fileURLToPath(new URL('../../scripts/q.mjs', import.meta.url));
const NODE_THEN_SCRIPT = /^\s*node\s+(?!-)/;
const SINGLE_QUOTED = /'[^']*'/g;
const DOUBLE_QUOTED = /"(?:[^"\\]|\\.)*"/g;
const MERGED_STREAMS = /(?<=\s)2>&1(?=\s|$)/g;
const SUBSTITUTION = /`|\$\(/;
const REDIRECT = /[<>]/;

function plainCall(segment) {
  if (!NODE_THEN_SCRIPT.test(segment)) return false;
  const expanded = segment.replace(SINGLE_QUOTED, ' ');
  return !SUBSTITUTION.test(expanded) && !REDIRECT.test(expanded.replace(DOUBLE_QUOTED, ' ').replace(MERGED_STREAMS, ' '));
}

export const ownQCall = (segment, script, cwd) => plainCall(String(segment))
  && realPath(resolve(cwd, toPath(script))).toLowerCase() === realPath(OWN_Q).toLowerCase();
