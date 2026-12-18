// extract-align.mjs — a cargo workspace that is not a git checkout (a `git archive` extract, a copied folder) must not reuse
// artifacts another tree built into the same target folder (KIT-T2139). Cargo frees a crate by mtime alone, and an archive's
// members keep their commit-time mtimes, older than the artifacts of the tree built before. Cargo's package hash is relative
// to the workspace root, so two extracts of different commits share artifacts in one target folder.
//
//   alignExtract(cwd, targetDir) -> { touched, error? }   never throws
//     The workspace root is the nearest Cargo.toml with a [workspace] table above cwd (else the nearest Cargo.toml). Every source
//     file cargo may fingerprint under it (SOURCE_EXTENSIONS, outside SKIPPED_DIRS) is hashed; a file whose hash differs from the
//     target folder's record, or is new, gets a fresh mtime. When the last build into the folder was a git checkout or nothing is
//     recorded for the folder, every source file counts as changed. A folder with no earlier build touches nothing.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { KIND, lastBuildKind, setLastBuildKind } from './last-build-kind.mjs';

const SOURCE_EXTENSIONS = new Set(['rs', 'toml', 'wgsl', 'glsl', 'frag', 'vert', 'ron', 'json', 'md', 'txt']);
const SKIPPED_DIRS = new Set(['target', '.git', 'node_modules', '.ai', 'dist']);
const MAX_HASHED_BYTES = 4 * 1024 * 1024;
const MAX_FILES = 200_000;
const WORKSPACE_TABLE = /^\s*\[workspace[\].]/m;

function workspaceRoot(cwd) {
  let nearest = '';
  for (let dir = cwd; ; dir = dirname(dir)) {
    const manifest = join(dir, 'Cargo.toml');
    if (existsSync(manifest)) {
      nearest ||= dir;
      try { if (WORKSPACE_TABLE.test(readFileSync(manifest, 'utf8'))) return dir; } catch { /* unreadable: keep climbing */ }
    }
    if (dirname(dir) === dir) return nearest;
  }
}

/** Every source file under `root` as relative path -> content hash (size and mtime for a file over MAX_HASHED_BYTES). */
function hashSources(root) {
  const files = new Map();
  const stack = [root];
  while (stack.length && files.size < MAX_FILES) {
    const dir = stack.pop();
    let entries = [];
    try { entries = readdirSync(dir, { withFileTypes: true }); } catch { continue; }
    for (const entry of entries) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) { if (!SKIPPED_DIRS.has(entry.name)) stack.push(path); continue; }
      if (!entry.isFile() || !SOURCE_EXTENSIONS.has(entry.name.split('.').pop().toLowerCase())) continue;
      try {
        const stat = statSync(path);
        const hash = stat.size > MAX_HASHED_BYTES ? `${stat.size}:${stat.mtimeMs}` : createHash('sha1').update(readFileSync(path)).digest('hex');
        files.set(relative(root, path).replace(/\\/g, '/'), hash);
      } catch { /* gone while walking */ }
    }
  }
  return files;
}

const ledgerFile = (targetDir) => join(targetDir, 'broker', 'content', 'extract.json');

function readLedger(targetDir) {
  try { return JSON.parse(readFileSync(ledgerFile(targetDir), 'utf8')); } catch { return null; }
}

function writeLedger(targetDir, files) {
  const file = ledgerFile(targetDir);
  mkdirSync(dirname(file), { recursive: true });
  const tmp = `${file}.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify(Object.fromEntries(files)));
  renameSync(tmp, file);
}

export function alignExtract(cwd, targetDir) {
  try {
    const root = workspaceRoot(cwd);
    if (!root || !targetDir) return { touched: 0 };
    const files = hashSources(root);
    const last = lastBuildKind(targetDir);
    const known = last === KIND.EXTRACT ? readLedger(targetDir) : null;
    const when = new Date();
    let touched = 0;
    if (known || last) {
      for (const [rel, hash] of files) {
        if (known && known[rel] === hash) continue;
        try { utimesSync(join(root, rel), when, when); touched++; } catch { /* gone between the walk and the stamp */ }
      }
    }
    writeLedger(targetDir, files);
    setLastBuildKind(targetDir, KIND.EXTRACT);
    return { touched };
  } catch (e) {
    return { touched: 0, error: e.message };
  }
}
