// ui-on-demand — the built UI (ui/dist) is never committed, so the resident server builds it when it has none (KIT-T1896).
// The build runs after the server listens and never blocks it; one build at a time per machine (a lock file under the web dir),
// and a stale lock from a crashed build is taken over after BUILD_LOCK_MS.
//
//   buildUiIfMissing({ uiDist, dir, build? }) -> 'present' | 'no-sources' | 'busy' | 'built' | 'failed'

import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { releaseLock, takeLock } from '../../hooks/lib/web-ui.mjs';
import { buildUi } from '../../scripts/ui-build.mjs';
import { uiIsBuilt } from './static-ui.mjs';

const BUILDING = 'ui-building.lock';
const BUILD_LOCK_MS = 5 * 60 * 1000;
const TSC_BIN = ['node_modules', 'typescript', 'bin', 'tsc'];

export async function buildUiIfMissing({ uiDist, dir, build = buildUi }) {
  if (uiIsBuilt(uiDist)) return 'present';
  const uiDir = dirname(uiDist);
  if (!existsSync(join(uiDir, 'package.json')) || !existsSync(join(uiDir, ...TSC_BIN))) return 'no-sources';
  if (!takeLock(dir, BUILDING, Date.now(), BUILD_LOCK_MS)) return 'busy';
  try {
    return (await build(uiDir)) === 0 ? 'built' : 'failed';
  } catch {
    return 'failed';
  } finally {
    releaseLock(dir, BUILDING);
  }
}
