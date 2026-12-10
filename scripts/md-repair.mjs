#!/usr/bin/env node
// md-repair — lists the store items a cleanup damaged and writes their text from before it (KIT-T1900). An item a cleanup touched has
// an `(edit) <Section> replaced` History line since --since; its body's backtick count is compared with the newest earlier version in
// the store's git history, asked about that one file only, three commits at a time. A differing count is damage: the id and counts
// are printed and the earlier body goes to <out>/<id>.orig.md. No store file is written.
//
//   node scripts/md-repair.mjs <project> [--since <YYYY-MM-DD>] [--out <dir>]     (out defaults to target/md-repair)
//
//   backtickCount(text) / cleanupEdits(history, since) / originalBody(file, since, git?) / repairProject(project, options)

import { execFile } from 'node:child_process';
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { splitFrontmatter } from './frontmatter.mjs';
import { isMain } from './is-main.mjs';
import { splitHistory } from './md-body.mjs';
import { projectItems, selectProjects } from './md-store.mjs';

const run = promisify(execFile);
const DEFAULT_SINCE = '2026-12-10';
const OUT_DIR = join(dirname(fileURLToPath(import.meta.url)), '..', 'target', 'md-repair');
const PAGE = 3;
const MAX_VERSIONS = 30;
const GIT_BUFFER = 64 * 1024 * 1024;
const WORKERS = 6;
const EDIT_LINE = /^- \[(\d{4}-\d{2}-\d{2})[^\]]*\] \(edit\) \w+ replaced/gm;

export const backtickCount = (text) => (String(text).match(/`/g) || []).length;

/** How many `(edit) … replaced` History lines are stamped on or after `since` (YYYY-MM-DD). */
export const cleanupEdits = (history, since) => [...String(history).matchAll(EDIT_LINE)].filter((m) => m[1] >= since).length;

const gitOut = async (dir, args) => (await run('git', ['-C', dir, ...args], { maxBuffer: GIT_BUFFER, windowsHide: true })).stdout;

function parts(text) {
  const fm = splitFrontmatter(text);
  return fm ? splitHistory(fm.rest) : null;
}

/** The body of the newest committed version of `file` that holds no cleanup edit since `since`: { sha, region } or null. */
export async function originalBody(file, since, git = gitOut) {
  const dir = dirname(file);
  const name = basename(file);
  for (let skip = 0; skip < MAX_VERSIONS; skip += PAGE) {
    const shas = (await git(dir, ['log', '--format=%h', '-n', String(PAGE), `--skip=${skip}`, '--', name])).split('\n').filter(Boolean);
    for (const sha of shas) {
      const p = parts(await git(dir, ['show', `${sha}:./${name}`]));
      if (p && cleanupEdits(p.tail, since) === 0) return { sha, region: p.region };
    }
    if (shas.length < PAGE) return null;
  }
  return null;
}

/** Every item with a cleanup edit since `since`, checked against its earlier version: { touched, damaged, noEarlierVersion, failed }. */
export async function repairProject(project, { since = DEFAULT_SINCE, git } = {}) {
  const touched = projectItems(project).flatMap((item) => {
    const p = parts(readFileSync(item.path, 'utf8'));
    return p && cleanupEdits(p.tail, since) > 0 ? [{ item, region: p.region }] : [];
  });
  const report = { touched: touched.length, damaged: [], noEarlierVersion: [], failed: [] };
  let next = 0;
  const worker = async () => {
    for (let i = next++; i < touched.length; i = next++) {
      const { item, region } = touched[i];
      try {
        const original = await originalBody(realpathSync(item.path), since, git);
        if (!original) report.noEarlierVersion.push(item.id);
        else if (backtickCount(original.region) !== backtickCount(region)) report.damaged.push({ id: item.id, before: backtickCount(original.region), now: backtickCount(region), sha: original.sha, original: `${original.region.trim()}\n` });
      } catch (e) {
        report.failed.push({ id: item.id, reason: e.message.split('\n')[0] });
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(WORKERS, touched.length) }, worker));
  report.damaged.sort((a, b) => a.id.localeCompare(b.id, undefined, { numeric: true }));
  return report;
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const flag = (name) => { const at = args.indexOf(name); return at === -1 ? '' : args[at + 1]; };
  const project = args.find((a, i) => !a.startsWith('--') && !['--since', '--out'].includes(args[i - 1]));
  if (!project) { console.error('usage: md-repair.mjs <project> [--since <YYYY-MM-DD>] [--out <dir>]'); process.exit(2); }
  try {
    const out = resolve(flag('--out') || OUT_DIR);
    const [selected] = selectProjects(project);
    const report = await repairProject(selected, { since: flag('--since') || DEFAULT_SINCE });
    mkdirSync(out, { recursive: true });
    for (const d of report.damaged) {
      writeFileSync(join(out, `${d.id}.orig.md`), d.original);
      process.stdout.write(`${d.id}: backticks ${d.before} before, ${d.now} now (version ${d.sha}) -> ${join(out, `${d.id}.orig.md`)}\n`);
    }
    process.stdout.write(`md-repair: ${project}: ${report.touched} item(s) touched by a cleanup, ${report.damaged.length} damaged, ${report.noEarlierVersion.length} with no earlier version${report.failed.length ? `, ${report.failed.length} git failure(s)` : ''}\n`);
    if (report.noEarlierVersion.length) process.stdout.write(`no earlier version: ${report.noEarlierVersion.join(' ')}\n`);
    for (const f of report.failed) process.stdout.write(`git failed for ${f.id}: ${f.reason}\n`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
