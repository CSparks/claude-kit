// hook-file.mjs — where a JavaScript hook file lies: hooks/legacy/ holds the retired ones, hooks/ those something still runs.
//
//   hookFile(name) -> the absolute path of `name` in hooks/legacy/, else of the one in hooks/ (also when neither exists)

import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import '../../lib/under-test.mjs';

export const LEGACY_HOOKS = dirname(dirname(fileURLToPath(import.meta.url)));
const HOOKS = dirname(LEGACY_HOOKS);

export function hookFile(name) {
  const retired = join(LEGACY_HOOKS, name);
  return existsSync(retired) ? retired : join(HOOKS, name);
}
