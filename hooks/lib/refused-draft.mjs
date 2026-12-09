// refused-draft — a refused gated call saved as a dry-run draft (KIT-T1875), so the refusal names the one command that judges
// the fixed call against every check at once before it is sent again. Written under the machine temp folder, never in a
// repo, and skipped under a gate dry run (lib/gate-dry-flag.mjs) so `q gates <gate> --draft` writes nothing.
//
//   saveRefusedDraft(gate, draft, id) -> the file written, '' when skipped or on any error
//   draftLine(gate, file)             -> the refusal's closing line: the dry run of that file, or of a file the writer makes

import { mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { isGateDryRun } from './gate-dry-flag.mjs';

const DRAFT_FOLDER = 'claude-kit-drafts';
const SAFE_ID = /[^\w-]/g;

export function saveRefusedDraft(gate, draft, id) {
  if (isGateDryRun()) return '';
  try {
    const dir = join(tmpdir(), DRAFT_FOLDER);
    mkdirSync(dir, { recursive: true });
    const file = join(dir, `${gate}-${String(id || Date.now()).replace(SAFE_ID, '')}.json`);
    writeFileSync(file, `${JSON.stringify(draft, null, 2)}\n`);
    return file.replace(/\\/g, '/');
  } catch {
    return '';
  }
}

export const draftLine = (gate, file) => (file
  ? `Before you resend: this call is saved as ${file}. Edit that file with the fixes, run q gates ${gate} --draft ${file} until it prints PASS, then send what it holds.`
  : `Before you resend: write the call to a file and run q gates ${gate} --draft <file.json> until it prints PASS.`);
