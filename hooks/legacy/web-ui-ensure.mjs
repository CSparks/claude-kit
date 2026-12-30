#!/usr/bin/env node
// Rider (lib/riders.mjs) on session start, every prompt, every tool call and every stop: keeps the kit web UI up while any Claude
// session or agent runs, in any project (KIT-D185). Marks the machine active, starts the resident server (port 4319, the data API)
// and the Vite page server (port 5173, lib/vite-dev.mjs) when none answers, detached and hidden. Waits only for one local port
// probe, fails open, and prints nothing except, once per machine, the command that sets the kit checkout while it is unset.

import { ensureUp, isPagePublished, serverFile, touchActive, webDir } from '../lib/web-ui.mjs';
import { ensureVite, unsetNotice } from '../lib/vite-dev.mjs';

try {
  if (isPagePublished()) touchActive(webDir());
  else ensureUp({ dir: webDir(), serverFile: serverFile() });
  await ensureVite({ dir: webDir() });
  process.stdout.write(unsetNotice(webDir()));
} catch {
  /* the web UI is a convenience; a hook never fails for it */
}
process.exit(0);
