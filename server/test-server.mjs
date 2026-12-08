// test-server — starts the web UI's real entry point as its own process, as published, for a browser test.
//
//   startServer({ base, registry })  -> { port, url(path), stop() }
//     base      a scratch folder; the server runs inside it so it finds no project of its own
//     registry  { projects: { folder: repoPath } } written to a file the server reads as its registry
// The caller sets CLAUDE_HOME before the call when the test fills the asked store.

import { spawn } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { freePort } from './browser-dom.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const START_LIMIT_MS = 15000;
const STOP_PAUSE_MS = 500;

const stopTree = (child) => (process.platform === 'win32' ? spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }) : child.kill());

export async function startServer({ base, registry }) {
  const registryFile = join(base, 'registry.json');
  writeFileSync(registryFile, JSON.stringify(registry));
  const port = await freePort();
  const child = spawn(process.execPath, [join(ROOT, 'server', 'index.mjs')], {
    env: { ...process.env, CLAUDE_KIT_REGISTRY: registryFile, CLAUDE_PLUGIN_ROOT: join(base, 'plugin'), KIT_SERVER_PORT: String(port), KIT_WEB_CLAUDE_CHECK: 'none' },
    cwd: base, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
  });
  await new Promise((resolve, reject) => {
    const limit = setTimeout(() => reject(new Error('the server did not start')), START_LIMIT_MS);
    child.stdout.on('data', (chunk) => { if (String(chunk).includes('listening')) { clearTimeout(limit); resolve(); } });
  });
  return {
    port,
    url: (path) => `http://127.0.0.1:${port}${path}`,
    stop: async () => { stopTree(child); await new Promise((resolve) => setTimeout(resolve, STOP_PAUSE_MS)); },
  };
}
