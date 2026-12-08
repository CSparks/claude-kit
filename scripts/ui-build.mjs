#!/usr/bin/env node
// ui-build — builds the web UI into ui/dist and records the fingerprint of its sources (scripts/ui-sources.mjs).
// Run `npm run ui:build` after any change under ui/, then commit ui/dist: the publish refuses a build older than its sources.

import { spawnSync } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from './is-main.mjs';
import { writeDistHash } from './ui-sources.mjs';

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');

if (isMain(import.meta.url)) {
  const built = spawnSync('npm run build', { cwd: UI, stdio: 'inherit', shell: true, windowsHide: true });
  if (built.status !== 0) process.exit(built.status ?? 1);
  writeDistHash(UI);
  process.stdout.write('ui/dist built and fingerprinted\n');
}
