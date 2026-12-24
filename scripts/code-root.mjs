// code-root.mjs — the checkout q's code verbs (code, sym, file) index, for the in-process CLI and the resident server alike.
//
//   codeRoot(cwd, explicitRoot) -> directory
//     an explicit --root wins; else the checkout of the nearest store above `cwd`, unless that checkout does not contain
//     `cwd` (a framework submodule or a second clone owned by a store registered elsewhere), where the cwd's own git
//     checkout answers (KIT-T2231). A folder whose nearest store is only the unbounded catch-all searches its own git repo
//     (KIT-T1603), so a repo with no .ai store is still searchable; outside every repo the catch-all stands.

import { realpathSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';
import { resolveStoreRoot, isUnbounded } from '../hooks/lib/unbounded.mjs';
import { checkoutOfStoreRoot } from '../hooks/lib/store-link.mjs';
import { gitRoot } from '../hooks/lib/paths.mjs';

function repoOf(cwd) {
  try { return gitRoot(cwd) || ''; } catch { return ''; }
}

const real = (path) => {
  try { return realpathSync.native(path); } catch { return resolve(path); }
};

function contains(dir, path) {
  const rel = relative(real(dir), real(path));
  return !rel.startsWith('..') && !isAbsolute(rel);
}

export function codeRoot(cwd, explicitRoot) {
  if (explicitRoot) return checkoutOfStoreRoot(explicitRoot);
  const store = resolveStoreRoot(cwd);
  if (!store || isUnbounded(store)) return repoOf(cwd) || checkoutOfStoreRoot(store || cwd);
  const checkout = checkoutOfStoreRoot(store);
  return contains(checkout, cwd) ? checkout : repoOf(cwd) || checkout;
}
