#!/usr/bin/env node
// ui-build — builds the web UI into ui/dist (never committed). The Vite page server (hooks/lib/vite-dev.mjs) shows ui/src live and
// needs no build; the resident server on port 4319 builds ui/dist itself when it has none (server/lib/ui-on-demand.mjs).
//
//   buildUi(uiDir?) -> Promise<number>: the exit status of `npm run build` in the ui folder

import { spawn } from 'node:child_process';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from './is-main.mjs';

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');

export const buildUi = (uiDir = UI) => new Promise((resolve) => {
  const child = spawn('npm run build', { cwd: uiDir, stdio: 'inherit', shell: true, windowsHide: true });
  child.on('error', () => resolve(1));
  child.on('close', (status) => resolve(status ?? 1));
});

if (isMain(import.meta.url)) {
  const status = await buildUi();
  if (status === 0) process.stdout.write('ui/dist built\n');
  process.exit(status);
}
