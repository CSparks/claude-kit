#!/usr/bin/env node
// The id integrity check over time-stamped captures: the whole file stem is their identity.
// Run: node scripts/check-ids.test.mjs
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkIds, idFromFilename } from './id-utils.mjs';

let pass = 0;
let fail = 0;
const ok = (name, cond, detail = '') => {
  if (cond) pass += 1;
  else fail += 1;
  console.log(`${cond ? 'ok  ' : 'FAIL'} ${name}${cond ? '' : ` ${detail}`}`);
};

const root = mkdtempSync(join(tmpdir(), 'kit-check-ids-'));
const put = (rel, text) => writeFileSync(join(root, '.ai', rel), text);
mkdirSync(join(root, '.ai', 'inbox'), { recursive: true });
mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
put('inbox/specimen-20261217-185842.md', '# one\n');
put('inbox/specimen-20261217-185857.md', '# two\n');
put('tickets/X-T001-first.md', '---\nid: X-T001\n---\n');
put('tickets/X-T001-second.md', '---\nid: X-T001\n---\n');

const { duplicates, mismatches } = checkIds(root);
ok('two same-day captures are not duplicates and the true duplicate still is',
  duplicates.length === 1 && duplicates[0].id === 'X-T001', JSON.stringify(duplicates));
ok('no mismatch', mismatches.length === 0, JSON.stringify(mismatches));

const names = [
  ['specimen-20261217-185842.md', 'specimen-20261217-185842'],
  ['HOD-T045-foo.md', 'HOD-T045'],
  ['S2-T001-a.md', 'S2-T001'],
  ['D-010-x.md', 'D-010'],
  ['R045.md', 'R045'],
  ['KIT-T100-20261217-185842.md', 'KIT-T100'],
  ['KIT-T100-2026-plan.md', 'KIT-T100'],
  ['specimen-20261217.md', 'specimen-20261217'],
  ['2026-12-16-foo.md', ''],
];
for (const [file, id] of names) ok(`id of ${file}`, idFromFilename(file) === id, `got '${idFromFilename(file)}'`);

rmSync(root, { recursive: true, force: true });
console.log(`\ncheck-ids: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
