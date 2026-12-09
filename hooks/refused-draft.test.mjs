// refused-draft (KIT-T1875): a refused call is saved in a per-user folder of the kit state, never through a planted link —
// a link or file already at the target path is not written through, and a draft folder that is a link is not used.
// Run: node hooks/refused-draft.test.mjs

import { existsSync, mkdirSync, readFileSync, readdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';
import { draftFolder, saveRefusedDraft, writeExclusive } from './lib/refused-draft.mjs';

const { ok, done } = reporter('refused-draft');
const VICTIM_TEXT = 'do not overwrite\n';

// A link to a file needs a privilege on Windows a junction does not; a test that cannot plant one says so.
function plant(target, at, type) {
  try { symlinkSync(target, at, type); return true; } catch { return false; }
}

try {
  const state = tmpDir('refused-draft-state-');
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const saved = saveRefusedDraft('agent', { prompt: 'x' }, 'toolu_1');
  ok('a draft lands in the per-user kit state folder', saved.startsWith(state.replace(/\\/g, '/')) && JSON.parse(readFileSync(saved, 'utf8')).prompt === 'x', saved);
  ok('two refusals of one call get two files', saveRefusedDraft('agent', { prompt: 'y' }, 'toolu_1') !== saved);

  const outside = tmpDir('refused-draft-victim-');
  const victim = join(outside, 'victim.txt');
  writeFileSync(victim, VICTIM_TEXT);
  const dir = draftFolder();
  const trap = join(dir, 'trap.json');
  const linked = plant(victim, trap, 'file');
  if (!linked) writeFileSync(trap, VICTIM_TEXT);
  ok(`a ${linked ? 'link' : 'file (no link privilege here)'} planted at the target path is not written through`, writeExclusive(trap, 'attack\n') === false && readFileSync(victim, 'utf8') === VICTIM_TEXT);

  const linkedState = tmpDir('refused-draft-linked-');
  const elsewhere = tmpDir('refused-draft-elsewhere-');
  const plantedFolder = plant(elsewhere, join(linkedState, 'refused-drafts'), 'junction');
  process.env.CLAUDE_KIT_TURN_STATE = linkedState;
  ok('a draft folder that is a link is not used, and nothing is written into its target', plantedFolder && draftFolder() === '' && saveRefusedDraft('agent', { prompt: 'z' }, 'toolu_2') === '' && readdirSync(elsewhere).length === 0);

  process.env.CLAUDE_KIT_TURN_STATE = join(state, 'fresh');
  mkdirSync(process.env.CLAUDE_KIT_TURN_STATE, { recursive: true });
  ok('a missing folder is created on first use', draftFolder() !== '' && existsSync(join(process.env.CLAUDE_KIT_TURN_STATE, 'refused-drafts')));
} finally {
  cleanup();
}
done();
