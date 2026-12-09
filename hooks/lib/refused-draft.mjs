// refused-draft — a refused gated call saved as a dry-run draft (KIT-T1875), so the refusal names the one command that judges
// the fixed call against every check at once before it is sent again. Written in a folder only this user can write
// (lib/private-dir.mjs), never in a repo or the shared temp folder, and skipped under a gate dry run (lib/gate-dry-flag.mjs).
// Each file gets a random name and is opened exclusively, so a planted link or file at the path is never written through.
//
//   saveRefusedDraft(gate, draft, id) -> the file written, '' when skipped, when no safe folder exists, or on any error
//   draftLine(gate, file)             -> the refusal's closing line: the dry run of that file, or of a file the writer makes

import { randomBytes } from 'node:crypto';
import { join } from 'node:path';
import { isGateDryRun } from './gate-dry-flag.mjs';
import { privateDir, writeExclusive } from './private-dir.mjs';

export const DRAFT_FOLDER = 'refused-drafts';
const SAFE_ID = /[^\w-]/g;
const NAME_RANDOM_BYTES = 6;

export function saveRefusedDraft(gate, draft, id) {
  if (isGateDryRun()) return '';
  const dir = privateDir(DRAFT_FOLDER);
  if (!dir) return '';
  const name = `${gate}-${String(id || Date.now()).replace(SAFE_ID, '')}-${randomBytes(NAME_RANDOM_BYTES).toString('hex')}.json`;
  const file = join(dir, name);
  return writeExclusive(file, `${JSON.stringify(draft, null, 2)}\n`) ? file.replace(/\\/g, '/') : '';
}

export const draftLine = (gate, file) => (file
  ? `Before you resend: this call is saved as ${file}. Edit that file with the fixes, run q gates ${gate} --draft ${file} until it prints PASS, then send what it holds.`
  : `Before you resend: write the call to a file and run q gates ${gate} --draft <file.json> until it prints PASS.`);
