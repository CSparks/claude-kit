// refused-draft — a refused gated call saved as a dry-run draft (KIT-T1875), so the refusal names the one command that judges
// the fixed call against every check at once before it is sent again. Written in a per-user folder under the machine-local
// kit state (lib/turn-state.mjs stateDir), never in a repo, and skipped under a gate dry run (lib/gate-dry-flag.mjs).
// The folder is created 0700 and used only when it is a real directory (not a link) owned by this user; each file gets a
// random name and is opened exclusively (`wx`, 0600), so a planted link or file at the path is never written through.
//
//   saveRefusedDraft(gate, draft, id) -> the file written, '' when skipped or on any error
//   draftFolder()                     -> the folder, '' when it is missing, a link or owned by another user
//   writeExclusive(file, text)        -> true when a new file was created and written; false when anything stood there
//   draftLine(gate, file)             -> the refusal's closing line: the dry run of that file, or of a file the writer makes

import { closeSync, lstatSync, mkdirSync, openSync, writeSync } from 'node:fs';
import { randomBytes } from 'node:crypto';
import { join } from 'node:path';
import { isGateDryRun } from './gate-dry-flag.mjs';
import { stateDir } from './turn-state.mjs';

const DRAFT_FOLDER = 'refused-drafts';
const SAFE_ID = /[^\w-]/g;
const FOLDER_MODE = 0o700;
const FILE_MODE = 0o600;
const NAME_RANDOM_BYTES = 6;

const ownedByMe = (stat) => typeof process.getuid !== 'function' || stat.uid === process.getuid();

export function draftFolder() {
  try {
    const dir = join(stateDir(), DRAFT_FOLDER);
    mkdirSync(dir, { recursive: true, mode: FOLDER_MODE });
    const stat = lstatSync(dir);
    return stat.isDirectory() && !stat.isSymbolicLink() && ownedByMe(stat) ? dir : '';
  } catch {
    return '';
  }
}

export function writeExclusive(file, text) {
  let fd;
  try {
    fd = openSync(file, 'wx', FILE_MODE);
    writeSync(fd, text);
    return true;
  } catch {
    return false;
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

export function saveRefusedDraft(gate, draft, id) {
  if (isGateDryRun()) return '';
  const dir = draftFolder();
  if (!dir) return '';
  const name = `${gate}-${String(id || Date.now()).replace(SAFE_ID, '')}-${randomBytes(NAME_RANDOM_BYTES).toString('hex')}.json`;
  const file = join(dir, name);
  return writeExclusive(file, `${JSON.stringify(draft, null, 2)}\n`) ? file.replace(/\\/g, '/') : '';
}

export const draftLine = (gate, file) => (file
  ? `Before you resend: this call is saved as ${file}. Edit that file with the fixes, run q gates ${gate} --draft ${file} until it prints PASS, then send what it holds.`
  : `Before you resend: write the call to a file and run q gates ${gate} --draft <file.json> until it prints PASS.`);
