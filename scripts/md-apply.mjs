#!/usr/bin/env node
// md-apply — writes a reformatted body into a store item, only when no word changed (KIT-D188). The body is everything between the
// frontmatter and `## History`; the write is `t edit --section Body` (t-edit.mjs), so the frontmatter stays byte for byte and a
// History line records it. The check (md-fidelity.mjs): the word sequence of the new body, markdown and whitespace stripped, equals
// the old one; the `## ` headings and the checkbox states are unchanged. Anything else is refused with the diff, item untouched.
//
//   node scripts/md-apply.mjs <id> <reformatted-file> [--project <name>] [--dry-run]   check, then write
//   node scripts/md-apply.mjs <id> --extract <out-file> [--project <name>]             write the item's body to a file for a reformatter
//
//   applyReformat({ item, text, dryRun }) -> { ok, applied, problems, diff }
//   extractBody(item)                     -> the body text to hand to a reformatter

import { readFileSync, writeFileSync } from 'node:fs';
import { isMain } from './is-main.mjs';
import { checkFidelity } from './md-fidelity.mjs';
import { findItem, readRegion } from './md-store.mjs';
import { editSectionIn } from './t-edit.mjs';

export function extractBody(item) {
  const parts = readRegion(item.path);
  if (!parts) throw new Error(`md-apply: ${item.id} has no frontmatter block`);
  return `${parts.region.trim()}\n`;
}

export function applyReformat({ item, text, dryRun = false }) {
  const parts = readRegion(item.path);
  if (!parts) throw new Error(`md-apply: ${item.id} has no frontmatter block`);
  if (!String(text).trim()) return { ok: false, applied: false, problems: ['the reformatted file is empty'], diff: '' };
  const verdict = checkFidelity(parts.region, text);
  if (!verdict.ok) return { ...verdict, applied: false };
  if (!dryRun) editSectionIn(item.aiDir, item.id, 'Body', text);
  return { ...verdict, applied: !dryRun };
}

function flag(args, name) {
  const at = args.indexOf(name);
  return at === -1 ? '' : args[at + 1];
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const [id] = args;
  const extract = flag(args, '--extract');
  const file = args.slice(1).find((a, i, all) => !a.startsWith('--') && !['--extract', '--project'].includes(all[i - 1]));
  if (!id || (!extract && !file)) {
    console.error('usage: md-apply.mjs <id> <reformatted-file> [--project <name>] [--dry-run] | md-apply.mjs <id> --extract <out-file> [--project <name>]');
    process.exit(2);
  }
  try {
    const item = findItem(id, flag(args, '--project') || undefined);
    if (extract) {
      writeFileSync(extract, extractBody(item));
      process.stdout.write(`md-apply: ${id} body written to ${extract}\n`);
    } else {
      const r = applyReformat({ item, text: readFileSync(file, 'utf8'), dryRun: args.includes('--dry-run') });
      if (!r.ok) {
        console.error(`md-apply: REFUSED ${id} (${item.project}): ${r.problems.join('; ')}\n${r.diff}`);
        process.exit(1);
      }
      process.stdout.write(`md-apply: ${id} ${r.applied ? 'reformatted' : 'would be reformatted (dry run)'} in ${item.project}\n`);
    }
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
