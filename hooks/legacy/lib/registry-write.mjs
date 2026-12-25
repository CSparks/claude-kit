// registry-write.mjs — a write to the machine registry (~/.claude/claude-kit-projects.json) by an agent (KIT-T2080).
// The registry names the kit-owned backup roots land-patch trusts, the data root and the excluded trees, so a file an agent
// could rewrite would let it move every one of them. Only the maintainer, outside an agent session, and the kit's own scripts
// (which never name the file in a command line) change it.
//
//   isRegistryPath(path) -> boolean                the file name, whatever the folder: a copy elsewhere is judged the same
//   registryToolWrite(toolName, input) -> hit|null  a Write or Edit whose file is the registry
//   registryShellWrites(command, { shell, readScript }) -> [hit]  a shell command that writes it (redirect, mv, cp over it, sed -i,
//       a node or python script that names it); only a command that names the file is read, so a script that builds the
//       name from pieces is beyond this check, which is the guard of an honest agent and not a sandbox
//     hit = { path, ambiguous?, ambiguity? }

import { basename } from 'node:path';
import { FS_WRITE, readTempScript, scanAllShellWrites } from '../../lib/shell-write-scan.mjs';

export const REGISTRY_FILE = 'claude-kit-projects.json';
const NAMED = /claude-kit-projects\.json/i;
const FILE_TOOLS = new Set(['Write', 'Edit', 'MultiEdit']);

export const isRegistryPath = (path) => basename(String(path || '').replace(/\\/g, '/')).toLowerCase() === REGISTRY_FILE;

export function registryToolWrite(toolName, input = {}) {
  return FILE_TOOLS.has(toolName) && isRegistryPath(input.file_path) ? { path: input.file_path } : null;
}

const hit = (path) => (isRegistryPath(path) ? { path } : null);
const codeHit = (code) => (FS_WRITE.test(code) && NAMED.test(code) ? { path: REGISTRY_FILE } : null);

export function registryShellWrites(command, { shell = '', readScript = readTempScript } = {}) {
  const text = String(command || '');
  if (!NAMED.test(text)) return [];
  const ambiguous = (ambiguity) => ({ path: REGISTRY_FILE, ambiguous: true, ambiguity });
  return scanAllShellWrites(text, { hit, codeHit, readScript, shell, judgeMoveSources: true, exemptByDestination: true, ambiguous })
    .filter((found) => found && !found.outsideTo);
}
