// last-build-kind.mjs — what kind of source tree built last into a target folder (KIT-T2139).
// The git ledger (content-align.mjs) and the extract ledger (extract-align.mjs) each know only their own builds. A build whose
// tree is of the other kind than the last one cannot trust its ledger, so it treats every source file as changed.
//
//   KIND = { GIT, EXTRACT }
//   lastBuildKind(targetDir) -> 'git' | 'extract' | ''   '' when the folder has no record
//   setLastBuildKind(targetDir, kind)

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const KIND = Object.freeze({ GIT: 'git', EXTRACT: 'extract' });
const markerFile = (targetDir) => join(targetDir, 'broker', 'content', 'last-build.json');

export function lastBuildKind(targetDir) {
  try { return JSON.parse(readFileSync(markerFile(targetDir), 'utf8')).kind || ''; } catch { return ''; }
}

export function setLastBuildKind(targetDir, kind) {
  mkdirSync(join(markerFile(targetDir), '..'), { recursive: true });
  writeFileSync(markerFile(targetDir), JSON.stringify({ kind }));
}
