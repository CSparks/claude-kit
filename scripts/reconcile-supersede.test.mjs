// One newer ticket may retire several: each older one records it, and `supersedes` holds one of them.

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { reconcileSupersede } from './reconcile-supersede.mjs';

const root = mkdtempSync(join(tmpdir(), 'kit-many-'));
process.env.CLAUDE_KIT_CACHE_DIR = join(root, 'cache');
process.env.CLAUDE_KIT_DB = join(root, 'q.sqlite');
const tickets = join(root, '.ai', 'tickets');

const write = (id, status, links) => writeFileSync(join(tickets, `${id}-a.md`),
  `---\nid: ${id}\ntitle: ${id} work\ntype: bug\nstatus: ${status}\n${links}\n---\nbody\n`);
const read = (id) => readFileSync(join(tickets, `${id}-a.md`), 'utf8');

try {
  mkdirSync(tickets, { recursive: true });
  writeFileSync(join(root, '.ai', 'config.yml'), 'ids:\n  key: "MNY"\n  pad: 3\n');
  write('MNY-T001', 'superseded', 'superseded_by: MNY-T003');
  write('MNY-T002', 'todo', 'superseded_by: MNY-T003');
  write('MNY-T003', 'todo', 'supersedes: MNY-T001');
  write('MNY-T004', 'superseded', 'superseded_by: MNY-T005');
  write('MNY-T005', 'todo', 'supersedes:');
  const newer = read('MNY-T003');

  const first = await reconcileSupersede(root);
  assert.equal(read('MNY-T003'), newer, 'the named link stays');
  assert.deepEqual(first.changed, ['MNY-T002.status -> superseded', 'MNY-T005.supersedes = MNY-T004 (reciprocal)']);
  assert.match(read('MNY-T005'), /^supersedes: MNY-T004$/m);
  assert.deepEqual((await reconcileSupersede(root)).changed, [], 'a second run reports nothing');
  console.log('reconcile-supersede: 4 passed');
} finally {
  rmSync(root, { recursive: true, force: true });
}
