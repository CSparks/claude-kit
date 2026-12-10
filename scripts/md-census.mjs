#!/usr/bin/env node
// md-census — finds the store items whose body is a wall of text (KIT-D188). Reads every ticket, decision, question, note, epic and
// request of one registered project or of all of them, measures each body (md-measure.mjs) and writes a JSON worklist ranked
// worst first, with counts per project and type. Reads only; the reformat is md-apply.mjs (see docs/md-cleanup.md).
//
//   node scripts/md-census.mjs <project|--all> [--out <file>]     default out: target/md-census/<project|all>.json
//
//   censusProject(project)  -> { counts, worklist } for one { name, aiDir }
//   buildCensus(selector)   -> the whole report (rule, per-project counts, ranked worklist)

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from './is-main.mjs';
import { measureBody, PARAGRAPH_WALL, SECTION_WALL } from './md-measure.mjs';
import { projectItems, readRegion, selectProjects } from './md-store.mjs';

const OUT_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'target', 'md-census');

const tally = () => ({ total: 0, walls: 0, unstructured: 0 });

export function censusProject(project) {
  const counts = { total: 0, walls: 0, unstructured: 0, unreadable: 0, byType: {} };
  const worklist = [];
  for (const item of projectItems(project)) {
    const parts = readRegion(item.path);
    if (!parts) { counts.unreadable += 1; continue; }
    const m = measureBody(parts.region);
    const type = (counts.byType[item.type] ??= tally());
    for (const t of [counts, type]) {
      t.total += 1;
      if (m.wall) t.walls += 1;
      if (!m.structured) t.unstructured += 1;
    }
    if (m.wall) worklist.push({ project: item.project, id: item.id, type: item.type, archived: item.archived, path: item.path, longestParagraph: m.longestParagraph, chars: m.chars, structured: m.structured, reasons: m.reasons });
  }
  return { counts, worklist };
}

export function buildCensus(selector) {
  const projects = {};
  const worklist = [];
  for (const project of selectProjects(selector)) {
    const result = censusProject(project);
    projects[project.name] = result.counts;
    worklist.push(...result.worklist);
  }
  worklist.sort((a, b) => b.longestParagraph - a.longestParagraph || b.chars - a.chars || a.id.localeCompare(b.id));
  worklist.forEach((entry, i) => { entry.rank = i + 1; });
  return { generated: new Date().toISOString(), rule: { paragraphOver: PARAGRAPH_WALL, sectionOverWithNoBlankLine: SECTION_WALL }, projects, worklist };
}

export function summary(report, file) {
  const lines = [`md-census: ${report.worklist.length} wall(s) written to ${file}`];
  for (const [name, c] of Object.entries(report.projects)) {
    lines.push(`${name}: ${c.walls} wall of ${c.total} items (${c.unstructured} with no markdown structure${c.unreadable ? `, ${c.unreadable} unreadable` : ''})`);
    for (const [type, t] of Object.entries(c.byType)) lines.push(`  ${type}: ${t.walls} of ${t.total}`);
  }
  return lines.join('\n');
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const outAt = args.indexOf('--out');
  const out = outAt === -1 ? '' : args[outAt + 1];
  const selector = args.find((a, i) => a !== '--out' && args[i - 1] !== '--out');
  if (!selector) { console.error('usage: md-census.mjs <project|--all> [--out <file>]'); process.exit(2); }
  try {
    const report = buildCensus(selector);
    const file = resolve(out || join(OUT_DIR, `${selector === '--all' ? 'all' : selector}.json`));
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, `${JSON.stringify(report, null, 2)}\n`);
    process.stdout.write(`${summary(report, file)}\n`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
