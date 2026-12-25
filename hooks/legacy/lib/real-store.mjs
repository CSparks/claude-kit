// real-store.mjs — whether a hit of the store-shell scan names a store that exists: a path with an `.ai` folder name counts only when it
// stands in a repository that has adopted the workflow (KIT-T2109). A backup copy under D:/dev/framework-backups/…/.ai/tickets/ lies in
// no repository and is no store write. The source of a proven cp only READS the store: the scan judges the copy's destination as a
// hit of its own, so the source hit (`outsideTo`) never stands.
//
// Two readings must agree to lift a hit (KIT-T2119): the lexical one, the git root of the text before each `.ai/` component, and the
// resolved one, the git root the whole path reaches after links and junctions (a central data repo behind a junctioned `.ai`). Either
// one finding an adopted project, or the two disagreeing, makes the hit stand.
//
//   storeHitStands(found, command, { shell, cwd }) -> true when the hit is a write of a real store: the gate refuses it
//     a hit with ambiguous quoting, a path with no `.ai` folder name (a central data root) and a git call that cannot run all stand
//     (the check fails closed)

import { join, resolve } from 'node:path';
import { adopted, centralDataRoot, gitRootOfFileChecked, isStorePath } from '../../lib/paths.mjs';
import { commandCwd } from '../../lib/shell-cwd.mjs';
import { toPath } from '../../lib/shell-segments.mjs';

const AI_FOLDER = /(?:^|\/)\.ai(?=\/)/g;

/** The text before each `.ai/` folder of a path, '' for a path that starts there ('/' for one rooted there). */
function prefixesBeforeStore(path) {
  const slashed = path.replace(/\\/g, '/');
  return [...slashed.matchAll(AI_FOLDER)].map((m) => slashed.slice(0, m.index) || (slashed.startsWith('/') ? '/' : ''));
}

/** The git root of the folder that would hold `.ai` at `dir`, and whether that repository has adopted the workflow. */
const lexicalAdopted = (dir) => {
  const root = gitRootOfFileChecked(join(dir, '.ai'));
  return { root, adopted: adopted(root) };
};

export function storeHitStands(found, command, { shell = '', cwd = process.cwd() } = {}) {
  if (found.outsideTo) return false;
  if (found.ambiguous || !isStorePath(found.path)) return true;
  try {
    const path = toPath(found.path);
    const dir = found.from || commandCwd(command, cwd, { upto: found.segment, shell });
    const bases = [...new Set([dir, cwd])];
    const lexical = bases.flatMap((base) => prefixesBeforeStore(path).map((prefix) => lexicalAdopted(resolve(base, prefix || '.'))));
    const resolvedRoot = gitRootOfFileChecked(resolve(dir, path));
    const central = lexical.some((l) => l.root && centralDataRoot(l.root) === resolvedRoot);
    return lexical.some((l) => l.adopted) || adopted(resolvedRoot) || central;
  } catch {
    return true;
  }
}
