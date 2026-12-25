// Tests for hooks/lib/build-tree.mjs — the session-start lines about build storage (KIT-T636, KIT-T2267).
// Run: node hooks/build-tree.test.mjs

import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { driveOf } from '../scripts/build-sweep/drives.mjs';
import { buildFolder, scratch } from '../scripts/build-sweep/fixture.mjs';
import { writeMeasure } from '../scripts/build-sweep/ledger.mjs';
import { GIB, storageConfigPath } from '../scripts/build-sweep/storage-config.mjs';
import { buildStorageLines } from './legacy/lib/build-tree.mjs';

const MS_PER_DAY = 86400000;
const BIG = 215 * GIB;
let passed = 0;
const ok = (name, cond) => { assert.ok(cond, name); passed += 1; };

const s = scratch('build-tree');
const profile = buildFolder(s.at('game', 'target'));
const drive = driveOf(profile);
const configure = (config) => writeFileSync(storageConfigPath(), JSON.stringify(config));
const ran = (daysAgo, extra = {}) => writeFileSync(join(s.home, 'build-sweep.log'), `${JSON.stringify({ at: new Date(Date.now() - daysAgo * MS_PER_DAY).toISOString(), removed: 0, bytes: 0, ...extra })}\n`);
const roomy = { mode: 'enforce', floorGb: 0.001, capGb: 1000 };
const unverifiedDirs = [{ dir: 'dirt-empire/target', drive: drive.id, bytes: BIG }, { dir: 'small/target', drive: drive.id, bytes: GIB }];

process.env.CLAUDE_KIT_SWEEP_SCHEDULED = '1';
configure(roomy);
ran(1, { unverifiedDirs });
writeMeasure(profile, { folder: s.at('game', 'target'), project: 'game', drive: drive.id, total: GIB, state: '', at: 0 });
assert.deepEqual(buildStorageLines(), [], 'enforced, running and roomy: silent');
passed += 1;

process.env.CLAUDE_KIT_SWEEP_SCHEDULED = '0';
ok('no scheduled job: says so with the install command', buildStorageLines().length === 1 && /not installed.*--install/.test(buildStorageLines()[0]));
process.env.CLAUDE_KIT_SWEEP_SCHEDULED = '1';
ran(5);
ok('a job that stopped running: says how long ago', /last ran 5d ago/.test(buildStorageLines()[0]));
writeFileSync(join(s.home, 'build-sweep.log'), '');
ok('a job that never ran: says so', /has never run/.test(buildStorageLines()[0]));

ran(1, { unverifiedDirs });
configure({ ...roomy, mode: 'report' });
ok('limits not enforced: one line names the file that switches them on', buildStorageLines().length === 1 && /ONLY REPORTED.*claude-kit-build-storage\.json/.test(buildStorageLines()[0]));

configure({ ...roomy, capGb: 1.05 });
const near = buildStorageLines();
ok('near the cap: drive, free space, limits and output by project', near.length === 2 && near[0].startsWith(`BUILD STORAGE NEAR ITS LIMIT: ${drive.id} `) && /game 1\.0 GB/.test(near[0]));
ok('KIT-T911: a large unverified folder on that drive is named, a small one is not', /dirt-empire\/target holds 215\.0 GB/.test(near[1]) && !near.some((l) => l.includes('small/target')));
configure({ ...roomy, floorGb: 10 ** 7 });
ok('under the floor counts as near too', /NEAR ITS LIMIT/.test(buildStorageLines()[0]));

s.remove();
console.log(`build-tree: ${passed} passed, 0 failed`);
