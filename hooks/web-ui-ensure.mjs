#!/usr/bin/env node
// Rider (lib/riders.mjs) on session start, every prompt, every tool call and every stop: keeps the kit web UI up while any Claude
// session or agent runs, in any project (KIT-D185). Marks the machine active, starts the resident server (port 4319, the data API)
// and the Vite page server (port 5173, lib/vite-dev.mjs) when none answers, detached and hidden. Prints nothing, waits only for
// one local port probe and fails open.

import { ensureUp, serverFile, webDir } from './lib/web-ui.mjs';
import { ensureVite } from './lib/vite-dev.mjs';

try {
  ensureUp({ dir: webDir(), serverFile: serverFile() });
  await ensureVite({ dir: webDir() });
} catch {
  /* the web UI is a convenience; a hook never fails for it */
}
process.exit(0);
