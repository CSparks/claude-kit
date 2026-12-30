#!/usr/bin/env node
// Tests for the parts of the reminders store that are still read here (KIT-T090): the scanReminders due-logic (lib.mjs) and
// the REM-### id minter (id-utils.mjs). The `rem` command: rust/crates/kit-records/tests/rem.rs.
// exit 0 = all pass.

import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { scanReminders } from '../hooks/lib.mjs';
import { nextReminderId } from './id-utils.mjs';

const MS_PER_DAY = 86400000;

let pass = 0;
let fail = 0;
const fixtures = [];

function ok(name, cond) {
  if (cond) { pass++; console.log('  ok    ' + name); }
  else      { fail++; console.log('  FAIL  ' + name); }
}

// A date-only ISO string N days from today (negative = past), e.g. day(-7) = a week ago.
function day(offset) {
  return new Date(Date.now() + offset * MS_PER_DAY).toISOString().slice(0, 10);
}

function makeRepo() {
  const root = mkdtempSync(join(tmpdir(), 'kit-rem-'));
  fixtures.push(root);
  mkdirSync(join(root, '.ai', 'reminders'), { recursive: true });
  writeFileSync(
    join(root, '.ai', 'config.yml'),
    'classifications:\n  reminder: { routes_to: reminders, blocking: never }\nids:\n  key: "TST"\n  pad: 3\n',
  );
  return root;
}

// Write a reminder file. `fm` is the full frontmatter body (so a test can omit/break fields).
function writeReminder(root, name, fm, body = '\n## Runbook\n\n## History\n- [2026-01-01 00:00] (created)\n') {
  writeFileSync(join(root, '.ai', 'reminders', name), `---\n${fm}\n---\n${body}`);
}

console.log('\nscanReminders: due / not-due / snoozed / disabled');
{
  const repo = makeRepo();
  writeReminder(repo, 'REM-001-due.md',     `id: REM-001\ntitle: overdue\nevery_days: 7\nlast_done: ${day(-10)}\nsnooze_until:\nenabled: true`);
  writeReminder(repo, 'REM-002-fresh.md',   `id: REM-002\ntitle: fresh\nevery_days: 7\nlast_done: ${day(0)}\nenabled: true`);
  writeReminder(repo, 'REM-003-snoozed.md', `id: REM-003\ntitle: snoozed\nevery_days: 7\nlast_done: ${day(-10)}\nsnooze_until: ${day(2)}\nenabled: true`);
  writeReminder(repo, 'REM-004-off.md',     `id: REM-004\ntitle: muted\nevery_days: 7\nlast_done: ${day(-30)}\nenabled: false`);
  writeReminder(repo, 'REM-005-snoozepast.md', `id: REM-005\ntitle: snoozepast\nevery_days: 7\nlast_done: ${day(-10)}\nsnooze_until: ${day(-1)}\nenabled: true`);

  const res = scanReminders(repo);
  const dueIds = res.due.map((d) => d.id);
  ok('overdue reminder is due (REM-001)', dueIds.includes('REM-001'));
  ok('fresh reminder is NOT due (REM-002)', !dueIds.includes('REM-002'));
  ok('future-snoozed reminder is NOT due (REM-003)', !dueIds.includes('REM-003'));
  ok('disabled reminder is NOT due (REM-004)', !dueIds.includes('REM-004'));
  ok('past-snoozed reminder is due again (REM-005)', dueIds.includes('REM-005'));
  ok('overdueDays computed (REM-001 = 3)', res.due.find((d) => d.id === 'REM-001').overdueDays === 3);
  ok('due sorted most-overdue first', res.due.length >= 2 && res.due[0].overdueDays >= res.due[res.due.length - 1].overdueDays);
  ok('total counts all valid reminders', res.total === 5);
}

console.log('\nscanReminders: due exactly at last_done + every_days (boundary)');
{
  const repo = makeRepo();
  writeReminder(repo, 'REM-001-boundary.md', `id: REM-001\ntitle: boundary\nevery_days: 7\nlast_done: ${day(-7)}\nenabled: true`);
  writeReminder(repo, 'REM-002-daybefore.md', `id: REM-002\ntitle: daybefore\nevery_days: 7\nlast_done: ${day(-6)}\nenabled: true`);
  const res = scanReminders(repo);
  const due = res.due.find((d) => d.id === 'REM-001');
  ok('due AT the boundary (last_done + every_days == today)', !!due);
  ok('boundary overdue = 0 (due today, not yet overdue)', due && due.overdueDays === 0);
  ok('one day BEFORE the boundary is NOT due', !res.due.some((d) => d.id === 'REM-002'));
}

console.log('\nscanReminders: malformed files are skipped, never thrown');
{
  const repo = makeRepo();
  // a genuinely frontmatter-less file (the AC's case), an empty file, and binary junk
  writeFileSync(join(repo, '.ai', 'reminders', 'REM-001-broken.md'), 'no frontmatter here, just :: weird : prose');
  writeFileSync(join(repo, '.ai', 'reminders', 'REM-002-empty.md'), '');
  writeFileSync(join(repo, '.ai', 'reminders', 'REM-003-binary.md'), Buffer.from([0xff, 0xfe, 0x00, 0x01, 0x02]));
  // plus one VALID due reminder, to prove the good one still surfaces past the bad ones
  writeReminder(repo, 'REM-004-good.md', `id: REM-004\ntitle: good\nevery_days: 7\nlast_done: ${day(-10)}\nenabled: true`);

  let threw = false;
  let res;
  try { res = scanReminders(repo); } catch { threw = true; }
  ok('scanReminders did NOT throw on malformed files', !threw);
  ok('the valid due reminder still surfaces', !!res && res.due.some((d) => d.id === 'REM-004'));
  ok('frontmatter-less files are not counted in total', !!res && res.total === 1);
}

console.log('\nnextReminderId: REM-001 → REM-002 (fixed, unkeyed)');
{
  const repo = makeRepo();
  ok('empty store mints REM-001', nextReminderId(repo) === 'REM-001');
  writeReminder(repo, 'REM-001-a.md', 'id: REM-001\ntitle: a\nevery_days: 7\nlast_done: 2026-01-01');
  ok('with REM-001 present mints REM-002', nextReminderId(repo) === 'REM-002');
  writeReminder(repo, 'REM-007-b.md', 'id: REM-007\ntitle: b\nevery_days: 7\nlast_done: 2026-01-01');
  ok('uses max trailing number (gap not reused): REM-008', nextReminderId(repo) === 'REM-008');
  // The id is unkeyed — does NOT carry the project key (TST) — so it cannot collide with TST-R*.
  ok('id is unkeyed (no project key prefix)', /^REM-\d+$/.test(nextReminderId(repo)));
}

for (const d of fixtures) {
  try { rmSync(d, { recursive: true, force: true }); } catch { /* best-effort */ }
}

console.log(`\n${pass} passed, ${fail} failed`);
if (fail > 0) process.exit(1);
