#!/usr/bin/env node
// Rider (lib/riders.mjs) on session start, every prompt, every tool call and every stop: keeps the kit web UI up while any Claude
// session or agent runs, in any project (KIT-D185). Marks the machine active and starts the server, detached and hidden, when no
// live one holds the lease. Prints nothing, never waits for the server and fails open.

import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { ensureUp, webDir } from './lib/web-ui.mjs';

const SERVER = join(dirname(fileURLToPath(import.meta.url)), '..', 'server', 'index.mjs');

try {
  ensureUp({ dir: webDir(), serverFile: SERVER });
} catch {
  /* the web UI is a convenience; a hook never fails for it */
}
process.exit(0);
