// q-rev.mjs — `q code <text> --rev <rev> [--path <file|dir>]…` searches the files of a commit as committed (KIT-T1834): for an
// agent beside a writer that is editing the tree. The named files (or the whole tree) are read from git into a scratch
// folder outside the repo, searched as `--dir` is, and removed; the checkout, the index and the code index are never touched.
// Answer paths read `path@<rev>:line`, a miss names the revision it searched.
//
//   revRows({ flags, root, searchIn, ... }) -> rows   searchIn(dir, index) answers the query over the scanned scratch folder

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { globToRegExp } from '../hooks/lib/exclusions.mjs';
import { isAbsolutePath, repoRelative } from './q-code-target.mjs';
import { listTree, readBlobs, repoTop, resolveRev } from './q-rev-git.mjs';
import { scanPathRows } from './q-scan-path.mjs';

const MAX_BLOB_BYTES = 5_000_000;
const MAX_FILES = 50_000;
const SHORT_SHA = 8;
const GLOB = /[*?]/;
const CONTEXT_OR_HIT = /^(.*?)((?::\d+(?:-\d+)?)|(?:-\d+))$/;

const note = (text) => [{ loc: '', text, scanned: true }];
const posix = (p) => p.replace(/\\/g, '/');

const matcher = (specs) => {
  const tests = specs.map((s) => (GLOB.test(s) ? globToRegExp(s) : null));
  return (rel) => specs.some((s, i) => (tests[i] ? tests[i].test(rel) : rel === s || rel.startsWith(`${s.replace(/\/+$/, '')}/`)));
};

function wantedFiles(top, sha, specs) {
  const literal = specs.length > 0 && specs.every((s) => !GLOB.test(s));
  const all = listTree(top, sha, literal ? specs : []);
  return literal || !specs.length ? all : all.filter((f) => matcher(specs)(f.rel));
}

function materialize(top, sha, files) {
  const dir = mkdtempSync(join(tmpdir(), 'q-rev-'));
  const kept = files.filter((f) => f.size <= MAX_BLOB_BYTES).slice(0, MAX_FILES);
  const blobs = readBlobs(top, sha, kept.map((f) => f.rel));
  for (const [rel, buf] of blobs) {
    mkdirSync(dirname(join(dir, rel)), { recursive: true });
    writeFileSync(join(dir, rel), buf);
  }
  return { dir, present: new Set(blobs.keys()), tooLarge: files.filter((f) => f.size > MAX_BLOB_BYTES).map((f) => f.rel), cut: files.length > MAX_FILES && kept.length === MAX_FILES };
}

function tagged(rows, { dir, present, rev, sha, tooLarge, cut }) {
  const scratch = posix(resolve(dir));
  const at = `@${rev}`;
  const naming = `${rev} (${sha.slice(0, SHORT_SHA)})`;
  const mapped = rows.map((r) => {
    if (!r.loc) return { ...r, text: String(r.text).split(scratch).join(naming) };
    if (present.has(r.loc)) return { ...r, loc: `${r.loc}${at}` };
    const m = CONTEXT_OR_HIT.exec(r.loc);
    return m && present.has(m[1]) ? { ...r, loc: `${m[1]}${at}${m[2]}` } : r;
  });
  const extra = [];
  if (tooLarge.length) extra.push(`NOT read at ${rev}: ${tooLarge.length} file${tooLarge.length === 1 ? '' : 's'} over ${MAX_BLOB_BYTES / 1_000_000} MB (${tooLarge.slice(0, 3).join(', ')}${tooLarge.length > 3 ? ', …' : ''})`);
  if (cut) extra.push(`STOPPED at ${MAX_FILES} files at ${rev}: name a directory with --path`);
  return [...mapped, ...extra.map((text) => ({ loc: '', text }))];
}

export async function revRows({ cmd, flags, root, searchIn }) {
  if (cmd !== 'code') return note(`q ${cmd}: --rev works with q code only; q lines <file> --rev <rev> reads a file at a revision`);
  if (flags.project !== undefined || flags.dir !== undefined || flags.repo !== undefined) return note('q code --rev searches the repo you stand in; run it from that repo instead of --dir, --repo or --project');
  const top = repoTop(root);
  const sha = top && resolveRev(top, flags.rev);
  if (!sha) return note(`q code --rev: unknown revision '${flags.rev}' (a commit, branch, tag or HEAD~1 of ${top || root})`);
  const specs = (flags.paths || []).map((p) => (isAbsolutePath(p) ? repoRelative(top, p) : p).replace(/^\.\//, ''));
  const files = wantedFiles(top, sha, specs);
  if (!files.length) return note(`searched 0 files at ${flags.rev} (${sha.slice(0, SHORT_SHA)}): ${specs.length ? `nothing under ${specs.join(', ')}` : 'the commit holds no files'} (--path names repo-relative files or directories)`);
  const tree = materialize(top, sha, files);
  try {
    const rows = await scanPathRows(tree.dir, tree.dir, (idx) => searchIn(tree.dir, idx));
    return tagged(rows, { ...tree, rev: flags.rev, sha });
  } finally {
    try { rmSync(tree.dir, { recursive: true, force: true }); } catch { /* a scratch folder that stays is harmless */ }
  }
}
