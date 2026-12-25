// The hand-write ledger (KIT-T706, KIT-T1945): no flag is ever evicted by later ones, and each call withdraws only its own,
// so a path stays refused at commit while any call's flag on it stands.
// Run: node hooks/hand-write-ledger.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, reporter } from '../test-harness.mjs';
import { handWriteHarness } from '../hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-ledger');

const FLOOD = 1200;

try {
  const { state, commit, fresh } = handWriteHarness();
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const { addHandWrites, clearHandWrite, handWrites, withdrawHandWrites } = await import('../lib/hand-writes.mjs');
  const { writeTurnState } = await import('../lib/turn-state.mjs');
  const { gitRoot } = await import('../lib.mjs');

  const d = fresh();
  const root = gitRoot(d);
  writeFileSync(join(d, 'src', 'a.mjs'), 'export const a = 9;\n');
  const refused = (sid) => commit(d, sid, ['src/a.mjs']).out.includes('KIT-T706');

  addHandWrites(root, 'S1', ['src/a.mjs'], Date.now(), 'call-A');
  const flood = Array.from({ length: FLOOD }, (_, i) => `gen/${i}.mjs`);
  addHandWrites(root, 'S1', flood, Date.now(), 'call-B');
  ok('a flood of later flags evicts no earlier one: the commit is still refused', refused('S1'));
  ok('and every flag of the flood is held too', handWrites(root, 'S1').size === FLOOD + 1);
  withdrawHandWrites(root, 'S1', flood, 'call-B');
  ok('withdrawing the flood leaves the earlier flag', handWrites(root, 'S1').size === 1 && refused('S1'));

  addHandWrites(root, 'S2', ['src/a.mjs'], Date.now(), 'call-A');
  addHandWrites(root, 'S2', ['src/a.mjs'], Date.now(), 'call-B');
  withdrawHandWrites(root, 'S2', ['src/a.mjs'], 'call-B');
  ok('one call withdrawing its flag leaves another call\'s flag on the same path: the commit is refused', refused('S2'));
  withdrawHandWrites(root, 'S2', ['src/a.mjs'], 'call-A');
  ok('with every flag withdrawn the commit passes', !refused('S2'));

  addHandWrites(root, 'S3', ['src/a.mjs'], Date.now(), 'call-A');
  addHandWrites(root, 'S3', ['src/a.mjs'], Date.now(), 'call-B');
  clearHandWrite(root, 'S3', 'src/a.mjs');
  ok('a re-save through Edit clears every call\'s flag', !refused('S3'));
  addHandWrites(root, 'S3', ['src/a.mjs'], Date.now(), 'call-C');
  ok('a hand write after the re-save is flagged again', refused('S3'));

  writeTurnState(root, { files: ['src/a.mjs'], at: {} }, 'handwrites-S4');
  ok('a flag an older hook version wrote is still held', refused('S4'));
  clearHandWrite(root, 'S4', 'src/a.mjs');
  ok('and a re-save clears it', !refused('S4'));
} finally {
  cleanup();
}
done();
