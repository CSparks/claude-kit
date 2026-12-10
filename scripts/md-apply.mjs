#!/usr/bin/env node
// md-apply — writes a reformatted body into a store item, only when no word changed (KIT-D188). The body is everything between the
// frontmatter and `## History`; the write is `t edit --section Body` (t-edit.mjs), so the frontmatter stays byte for byte and a
// History line records it. The check (md-fidelity.mjs): the word sequence of the new body, markdown and whitespace stripped, equals
// the old one; the `## ` headings, the checkbox states and the counts of backticks and `**` markers are unchanged. Anything else
// is refused with the diff, item untouched. After a write the web cache is hydrated for the item's repo (KIT-T1900).
//
//   node scripts/md-apply.mjs <id> <reformatted-file> [--project <name>] [--dry-run]   check, then write
//   ... --against <original-file>   repair: check the new body against that earlier body (md-repair.mjs writes it) instead of the current one
//   node scripts/md-apply.mjs <id> --extract <out-file> [--project <name>]             write the item's body to a file for a reformatter
//
//   applyReformat({ item, text, dryRun }) -> { ok, applied, problems, diff }
//   applyAndRefresh({ item, text, dryRun, hydrateFn? }) -> the same plus `cache` ({ ok, reason? }) after a write
//   refreshCache(item, hydrateFn?)        -> { ok, reason? }: hydrates the cache for item.root; never throws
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

export function applyReformat({ item, text, dryRun = false, against }) {
  const parts = readRegion(item.path);
  if (!parts) throw new Error(`md-apply: ${item.id} has no frontmatter block`);
  if (!String(text).trim()) return { ok: false, applied: false, problems: ['the reformatted file is empty'], diff: '' };
  const verdict = checkFidelity(against ?? parts.region, text);
  if (!verdict.ok) return { ...verdict, applied: false };
  if (!dryRun) editSectionIn(item.aiDir, item.id, 'Body', text);
  return { ...verdict, applied: !dryRun };
}

/** Re-reads the store into the web cache for the item's repo, so the next page load shows the write. Never throws: { ok, reason? }. */
export async function refreshCache(item, hydrateFn) {
  if (!item.root) return { ok: false, reason: `no repo root is known for ${item.project}; the web cache is not refreshed` };
  try {
    const run = hydrateFn || (await import('./hydrate-db.mjs')).hydrate;
    const result = await run({ root: item.root });
    return result?.ok === false ? { ok: false, reason: `the cache refresh was skipped (${result.reason})` } : { ok: true };
  } catch (e) {
    return { ok: false, reason: `the cache refresh failed: ${e.message}` };
  }
}

/** applyReformat, then the cache refresh after a write: { ...result, cache?: { ok, reason? } }. */
export async function applyAndRefresh({ item, text, dryRun = false, against, hydrateFn }) {
  const result = applyReformat({ item, text, dryRun, against });
  return result.applied ? { ...result, cache: await refreshCache(item, hydrateFn) } : result;
}

function flag(args, name) {
  const at = args.indexOf(name);
  return at === -1 ? '' : args[at + 1];
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const [id] = args;
  const extract = flag(args, '--extract');
  const file = args.slice(1).find((a, i, all) => !a.startsWith('--') && !['--extract', '--project', '--against'].includes(all[i - 1]));
  if (!id || (!extract && !file)) {
    console.error('usage: md-apply.mjs <id> <reformatted-file> [--project <name>] [--dry-run] [--against <original-file>] | md-apply.mjs <id> --extract <out-file> [--project <name>]');
    process.exit(2);
  }
  try {
    const item = findItem(id, flag(args, '--project') || undefined);
    if (extract) {
      writeFileSync(extract, extractBody(item));
      process.stdout.write(`md-apply: ${id} body written to ${extract}\n`);
    } else {
      const against = flag(args, '--against');
      const r = await applyAndRefresh({ item, text: readFileSync(file, 'utf8'), dryRun: args.includes('--dry-run'), against: against ? readFileSync(against, 'utf8') : undefined });
      if (!r.ok) {
        console.error(`md-apply: REFUSED ${id} (${item.project}): ${r.problems.join('; ')}\n${r.diff}`);
        process.exit(1);
      }
      process.stdout.write(`md-apply: ${id} ${r.applied ? 'reformatted' : 'would be reformatted (dry run)'} in ${item.project}\n`);
      if (r.cache && !r.cache.ok) process.stderr.write(`md-apply: warning: ${r.cache.reason}\n`);
    }
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
