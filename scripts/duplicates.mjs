#!/usr/bin/env node
// duplicates.mjs — the duplicate-code scan, run on request (KIT-D224): jscpd over one folder, its report printed.
//
//   duplicates <folder>
//
// Left out: build and dependency folders, the project's frozen legacy folder, data and document files, and what
// `.claude-kit-ignore.yaml` lists under `duplication`, `*` or `all`. Exit 0: at or under the threshold; 1: over it;
// 2: not run.

import { spawnSync } from 'node:child_process';
import { statSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import { projectRoot } from '../hooks/lib/paths.mjs';
import { legacyDir } from '../hooks/lib/config.mjs';
import { loadIgnoreConfig } from '../hooks/lib/exclusions.mjs';
import { nodeCli } from '../hooks/lib/exec.mjs';
import { isMain } from './is-main.mjs';

export const CHECK_ID = 'duplication';
export const THRESHOLD_PCT = 5;
export const MIN_LINES = 8;
export const MIN_TOKENS = 50;
export const IGNORED_DIRS = ['node_modules', 'dist', 'build', 'target', '.venv', 'vendor'];
export const SKIP_EXT = new Set(['lock', 'sum', 'json', 'md', 'yaml', 'yml', 'xml', 'csv', 'txt']);
const REPORT_MAX_BYTES = 64 * 1024 * 1024;
const NOT_RUN = 2;

/** The jscpd arguments the edit hook and this command share; the hook adds `--silent`, which drops the list of clones. */
export const scanArgs = (folder, ignored) => [
  '--threshold', String(THRESHOLD_PCT),
  '--min-lines', String(MIN_LINES),
  '--min-tokens', String(MIN_TOKENS),
  '--reporters', 'consoleFull',
  '--ignore', ignored.join(','),
  folder,
];

/** What a scan under `root` leaves out. An exclusion glob is root-relative; jscpd matches it at any depth. */
export function ignoreGlobs(root) {
  const legacy = legacyDir(root);
  const excluded = loadIgnoreConfig(root);
  const listed = [CHECK_ID, '*', 'all'].flatMap((key) => excluded[key] ?? []);
  return [
    ...[...IGNORED_DIRS, 'venv', '.git', ...(legacy ? [legacy] : [])].map((dir) => `**/${dir}/**`),
    ...[...SKIP_EXT].map((ext) => `**/*.${ext}`),
    ...listed.map((glob) => `**/${glob.replace(/^\.?\//, '').replace(/^\*\*\//, '')}`),
  ];
}

export function duplicates(argv, { cwd = process.cwd(), out = process.stdout, err = process.stderr } = {}) {
  if (argv.length !== 1 || argv[0].startsWith('-')) {
    err.write('usage: duplicates <folder>\n');
    return NOT_RUN;
  }
  const folder = resolve(cwd, argv[0]);
  if (!statSync(folder, { throwIfNoEntry: false })?.isDirectory()) {
    err.write(`duplicates: ${folder} is no folder\n`);
    return NOT_RUN;
  }
  const bin = nodeCli('jscpd', folder);
  if (!bin) {
    err.write('duplicates: jscpd is not installed (install: npm install -g jscpd)\n');
    return NOT_RUN;
  }
  const root = projectRoot(folder);
  // Root-relative with forward slashes: jscpd reads a backslash path as a pattern that matches no file, and matches the
  // ignore globs against the paths as given.
  const target = relative(root, folder).replaceAll('\\', '/') || '.';
  const left = target.split('/').find((part) => IGNORED_DIRS.includes(part));
  if (left) {
    err.write(`duplicates: ${folder} lies in a ${left} folder, which the scan leaves out\n`);
    return NOT_RUN;
  }
  const ran = spawnSync(process.execPath, [bin, ...scanArgs(target, ignoreGlobs(root))], {
    cwd: root, encoding: 'utf8', windowsHide: true, maxBuffer: REPORT_MAX_BYTES, env: { ...process.env, FORCE_COLOR: '0' },
  });
  // Over the threshold jscpd also throws, and its stack is no part of the finding.
  const report = `${ran.stdout ?? ''}${ran.stderr ?? ''}`.split('\n').filter((line) => !/^\s+at |^Error: /.test(line)).join('\n').trim();
  if (ran.status === null || (ran.status !== 0 && !/duplicated lines|clone found/i.test(report))) {
    err.write(`duplicates: jscpd did not finish (${ran.error?.message ?? `exit ${ran.status}`})\n${report}\n`);
    return NOT_RUN;
  }
  out.write(`${report || 'no duplicated blocks found'}\nduplicates: ${ran.status ? `over the ${THRESHOLD_PCT}% threshold` : `within the ${THRESHOLD_PCT}% threshold`} (${folder})\n`);
  return ran.status ? 1 : 0;
}

if (isMain(import.meta.url)) process.exitCode = duplicates(process.argv.slice(2));
