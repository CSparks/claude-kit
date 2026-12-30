#!/usr/bin/env node
// limits.test.mjs — limits, drives, last use, the ledger, the process list and the schedule, macOS by a fake platform (KIT-T2267).
// Run: node scripts/build-sweep/limits.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { nightlyDue } from '../build-sweep.mjs';
import { driveOf } from './drives.mjs';
import { DAY, aged, buildFolder, put, scratch, unit } from './fixture.mjs';
import { budgetHolds, inUse, processSnapshot } from './guard.mjs';
import { inventory } from './inventory.mjs';
import { accessTimesWork, dependencyUse } from './last-use.mjs';
import { allMeasures, claimSweep, knownFolders, ledgerDir, readMeasure, rememberFolder, writeMeasure } from './ledger.mjs';
import { limitState } from './drive-pass.mjs';
import { holdProfile } from './profile-lock.mjs';
import { launchdPlist, windowsRegisterScript } from './schedule.mjs';
import { GIB, limitsFor, readStorageConfig, storageConfigPath } from './storage-config.mjs';

let passed = 0;
const ok = (name, cond) => { assert.ok(cond, name); passed += 1; };
const same = (name, actual, expected) => { assert.deepEqual(actual, expected, name); passed += 1; };
const s = scratch('sweep-limits');
const H = { a: 'aaaaaaaaaaaaaaaa', b: 'bbbbbbbbbbbbbbbb' };

// 1. the limits
const drive = (gb, id = 'E:', free = gb) => ({ id, total: gb * GIB, free: free * GIB });
const inGb = (limits) => [limits.cap, limits.floor].map((b) => Math.round(b / GIB));
const defaults = readStorageConfig();
same('a missing file only reports', defaults.mode, 'report');
same('a 466 GB drive: half the drive, a tenth of it', inGb(limitsFor(drive(466), defaults)), [233, 47]);
same('a 15 TB drive: the largest cap and floor', inGb(limitsFor(drive(15000), defaults)), [250, 100]);
same('a 300 GB drive: the smallest floor', inGb(limitsFor(drive(300), defaults)), [150, 40]);
same('a 100 GB drive: never a floor over a quarter of it', inGb(limitsFor(drive(100), defaults)), [50, 25]);
writeFileSync(storageConfigPath(), '{ broken');
same('a file that cannot be read only reports', readStorageConfig().mode, 'report');
writeFileSync(storageConfigPath(), JSON.stringify({ mode: 'enforce', capGb: 80, floorGb: -5, drives: { 'e:': { floorGb: 12 } } }));
const own = readStorageConfig();
same('the machine value and the drive value override, a bad value does not', [own.mode, inGb(limitsFor(drive(466), own)), inGb(limitsFor(drive(466, 'D:'), own))], ['enforce', [80, 12], [80, 47]]);
const need = (free, output) => Math.round(limitState(drive(466, 'E:', free), output * GIB, defaults).need / GIB);
same('nothing to clear with room to spare; a clearing starts before the floor and goes to two floors', [need(75, 200), need(60, 200), need(200, 240), need(40, 100)], [0, 33, 42, 53]);

// 2. drives, on a fake macOS
const DEV = { system: 1, data: 2, fast: 3 };
const mac = {
  platform: 'darwin',
  realpath: (p) => {
    if (p === '/Users/me/dev/app/target/debug') return '/Volumes/Fast/app-debug';
    if (p.endsWith('/missing')) throw new Error('ENOENT');
    return p;
  },
  stat: (p) => ({ dev: p === '/' ? DEV.system : p === '/Volumes/Fast' || p.startsWith('/Volumes/Fast/') ? DEV.fast : p === '/Volumes' ? DEV.system : DEV.data }),
  statfs: () => ({ bsize: 4096, blocks: 1000, bavail: 250 }),
};
same('macOS: a link is judged by the volume it points to', driveOf('/Users/me/dev/app/target/debug', mac), { id: '/Volumes/Fast', total: 4096000, free: 1024000 });
same('macOS: /Users and /private are the one startup drive', [driveOf('/Users/me/dev', mac).id, driveOf('/private/tmp/x', mac).id], ['/', '/']);
same('a folder that does not exist yet is judged by its parent', driveOf('/Volumes/Fast/missing', mac).id, '/Volumes/Fast');
same('a drive that cannot be read is no drive', driveOf('/Users/me', { ...mac, statfs: () => { throw new Error('EIO'); } }), null);
ok('this machine: a real drive with real numbers', driveOf(s.root).total > driveOf(s.root).free && driveOf(s.root).free > 0);

// 3. the process list
const ps = (cmd, args) => (args[1].includes('comm') ? '  12 /usr/bin/rustc\n  13 /Applications/My App.app/Contents/MacOS/My App\n' : '  12 rustc --crate-name x --out-dir /Users/me/dev/app/target/debug/deps\n  13 /Applications/My App.app/Contents/MacOS/My App -x\n');
const macList = processSnapshot(ps, 'darwin');
same('macOS: names and arguments are joined by pid, spaces kept', macList[1], { pid: 13, name: 'My App', exe: '/Applications/My App.app/Contents/MacOS/My App', cmd: '/Applications/My App.app/Contents/MacOS/My App -x' });
const macFolder = (name) => ({ dir: `/Users/me/dev/${name}/target`, repo: `/Users/me/dev/${name}`, paths: [`/Users/me/dev/${name}/target`] });
ok('macOS: a compiler\'s --out-dir marks its own folder only', /rustc is running/.test(inUse(macFolder('app'), { processes: macList, holds: [] })) && inUse(macFolder('other'), { processes: macList, holds: [] }) === null);
ok('a folder whose name only starts the same is not in use', inUse(macFolder('ap'), { processes: macList, holds: [] }) === null);
same('a listing that fails or is empty is no evidence', [processSnapshot(() => { throw new Error('ETIMEDOUT'); }, 'darwin'), processSnapshot(() => '', 'darwin'), processSnapshot(() => '', 'win32')], [null, null, null]);
put(s.at('slots', 'slot-1'), 0, '{ half a rec');
same('a hold record that cannot be read is no evidence, and it is left there', [budgetHolds(s.at('slots')), existsSync(s.at('slots', 'slot-1'))], [null, true]);
same('no hold folder means no holds', budgetHolds(s.at('nowhere')), []);

// 4. last use
const debug = buildFolder(s.at('app', 'target'));
unit(debug, { pkg: 'x', unit: 'lib-x', hash: H.a, ageDays: 40, readDays: 3 });
const record = join(debug, '.fingerprint', `x-${H.a}`, 'lib-x');
const before = statSync(record).atimeMs;
const read = inventory(debug, { accessTimes: true });
same('the read of a unit\'s record is its last use', Math.round((Date.now() - read.items[0].lastUse) / DAY), 3);
same('taking the inventory moves no access time', statSync(record).atimeMs, before);
aged(debug, 30);
accessTimesWork(debug);
same('asking whether the drive notes reads leaves the folder as old as it was', [Math.round((Date.now() - statSync(debug).mtimeMs) / DAY), readdirSync(debug).some((n) => n.startsWith('.claude-kit'))], [30, false]);
same('a probe that could not be tried is no answer', accessTimesWork(s.at('nowhere')), null);
const hex = (n) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(n); return b.toString('hex'); };
const records = [['app', 1n, [2n], 1], ['lib', 2n, [3n], 30], ['base', 3n, [], 40], ['old', 4n, [], 40]].map(([name, print, deps, age]) => {
  const dir = s.at('records', name);
  put(join(dir, 'lib'), age, hex(print));
  put(join(dir, 'lib.json'), age, `{"deps":[${deps.map((d) => `[1,"d",false,${d}]`).join(',')}]}`);
  return { hash: name, dir, unitFile: 'lib', builtMs: Date.now() - age * DAY };
});
same('without access times a unit was used when its newest dependent was built', [...dependencyUse(records)].map(([name, at]) => [name, Math.round((Date.now() - at) / DAY)]), [['app', 1], ['lib', 1], ['base', 1], ['old', 40]]);

// 5. the ledger
rememberFolder(s.at('app', 'target'));
writeMeasure(debug, { total: 5, project: 'app', drive: 'E:', state: 'x', sizes: { a: 1 } });
same('a folder and its measure are read back', [knownFolders(), readMeasure(debug).total, allMeasures().length], [[s.at('app', 'target')], 5, 1]);
for (const name of readdirSync(ledgerDir())) writeFileSync(join(ledgerDir(), name), '{ torn');
same('a torn ledger reads as empty', [knownFolders(), readMeasure(debug), allMeasures()], [[], null, []]);
writeMeasure(debug, { total: 5, project: 'app', drive: 'E:', state: 'x' });
rmSync(debug, { recursive: true, force: true });
same('the measure of a folder that is gone is dropped', allMeasures(), []);
const release = claimSweep();
ok('one sweep at a time', release && claimSweep() === null);
release();
const next = claimSweep();
ok('the claim is free again', next);
next();

// 6. the schedule
const plist = launchdPlist('/opt/node', '/Users/a&b/kit/build-sweep.mjs');
ok('macOS: the agent runs the full pass every day at 3:30', /<string>--daily-suite<\/string>/.test(plist) && /StartCalendarInterval<\/key><dict><key>Hour<\/key><integer>3<\/integer><key>Minute<\/key><integer>30<\/integer><\/dict>/.test(plist) && plist.includes('a&amp;b'));
ok('Windows: the task runs the full pass every day at 3:30 and never repeats within the day', /-Daily -At '3:30'/.test(windowsRegisterScript()) && /--daily-suite/.test(windowsRegisterScript()) && !/-RepetitionInterval/.test(windowsRegisterScript()));
ok('Windows: the task runs under a console host without a window', /-Execute 'conhost\.exe' -Argument \('--headless "' \+ \$env:SWEEP_NODE/.test(windowsRegisterScript()));
const at = (hour) => new Date(2026, 5, 10, hour, 30);
same('the full pass: once a night, by day only when overdue', [nightlyDue(null, at(14)), nightlyDue(at(3).getTime() - DAY, at(3)), nightlyDue(at(3).getTime(), at(4)), nightlyDue(at(3).getTime(), at(14)), nightlyDue(at(3).getTime() - DAY, at(14))], [true, true, false, false, true]);

// 7. cargo's lock: the helper of this platform, and the macOS one where perl is present
const locked = buildFolder(s.at('locked', 'target'));
const helpers = [process.platform, ...(process.platform === 'win32' && spawnSync('perl', ['-v']).status === 0 ? ['darwin'] : [])];
for (const platform of helpers) {
  const first = await holdProfile(locked, platform);
  ok(`${platform}: the lock is had and a second one is refused`, first && await holdProfile(locked, platform) === null);
  await first.release();
  const again = await holdProfile(locked, platform);
  ok(`${platform}: a released lock can be had again`, again);
  await again.release();
}
rmSync(join(locked, '.cargo-lock'));
same('a folder without a lock file cannot be locked', await holdProfile(locked), null);

s.remove();
console.log(`build-sweep limits: ${passed} passed, 0 failed (lock helpers run: ${helpers.join(', ')})`);
