// q-lines.mjs — `q lines <file…> [--rev <rev>] [--range A-B | A- | N | -N] [--count] [--limit N]` (KIT-T1834): a line range of a
// file as committed at a revision or as it stands on disk, or its line count; a log outside every repo included. Read-only.
// --count answers `name  N` per file; otherwise a header row `name: lines a-b of N`, then `<line number>  <text>` rows from line 1
// when no range is given, stopping after --limit lines (DEFAULT_LINES, 0 = all) with the --range that continues.
// --clean-room refuses a file in the project's closed_paths (q-closed.mjs).
//
//   linesRows(args, cwd) -> rows; a revision follows the path in every answer: `src/a.cc@HEAD~1`

import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { readBlobs, repoTop, resolveRev } from './q-rev-git.mjs';
import { codeRoot } from './code-root.mjs';
import { openRoom } from './q-closed.mjs';

export const DEFAULT_LINES = 200;
const MAX_FILE_BYTES = 200_000_000;
const BYTES_PER_MB = 1_000_000;
const MAX_LINE_CHARS = 2000;
const BINARY_PROBE = 4096;
const VALUE_FLAGS = new Set(['--rev', '--range', '--limit']);
const RANGE = /^(?:(?<from>\d+)(?<dash>-(?<to>\d*))?|-(?<last>\d+))$/;

const note = (text) => ({ loc: '', text });

function parse(args) {
  const out = { files: [], rev: undefined, range: undefined, count: false, limit: DEFAULT_LINES, error: null };
  for (let i = 0; i < args.length; i++) {
    const a = String(args[i]);
    if (VALUE_FLAGS.has(a)) {
      const v = args[++i];
      if (v === undefined) out.error = `q lines: ${a} needs a value`;
      else if (a === '--rev') out.rev = String(v);
      else if (a === '--range') out.range = String(v);
      else out.limit = Number(v);
    } else if (a === '--count' || a === '-c') out.count = true;
    else if (a === '--clean-room') out.cleanRoom = true;
    else if (a.startsWith('--')) out.error = `q lines does not take ${a}`;
    else out.files.push(a);
  }
  return out;
}

// `A-B` (inclusive), `A-` (to the end), `N` (one line), `-N` (the last N lines) -> { from, to } for a file of `total` lines.
function span(range, total) {
  const g = RANGE.exec(range)?.groups;
  if (!g) return null;
  if (g.last) return { from: Math.max(1, total - Number(g.last) + 1), to: total };
  const from = Number(g.from);
  if (!g.dash) return { from, to: from };
  return { from, to: g.to ? Number(g.to) : total };
}

function textOf(buf) {
  if (buf.subarray(0, BINARY_PROBE).includes(0)) return null;
  const lines = buf.toString('utf8').split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  return lines;
}

// The path with its existing part in the spelling git reports (a short 8.3 or symlinked folder resolved), so it can be made relative to the work-tree top.
function realPath(abs) {
  const tail = [];
  let at = abs;
  while (!existsSync(at) && dirname(at) !== at) { tail.unshift(basename(at)); at = dirname(at); }
  return join(realpathSync.native(at), ...tail);
}

const resolved = new Map();
function committed(path, rev) {
  const abs = realPath(path);
  const top = repoTop(dirname(abs));
  if (!top) return { error: `${abs}: not inside a git repository` };
  const key = `${top}\0${rev}`;
  if (!resolved.has(key)) resolved.set(key, resolveRev(top, rev));
  const sha = resolved.get(key);
  if (!sha) return { error: `q lines --rev: unknown revision '${rev}' of ${top}` };
  const rel = relative(top, abs).replace(/\\/g, '/');
  const blob = readBlobs(top, sha, [rel]).get(rel);
  return blob ? { buf: blob } : { missing: true };
}

function fromDisk(abs) {
  if (!existsSync(abs) || !statSync(abs).isFile()) return { missing: true };
  if (statSync(abs).size > MAX_FILE_BYTES) return { error: `${abs}: over ${MAX_FILE_BYTES / BYTES_PER_MB} MB; read it with the Read tool by offset` };
  return { buf: readFileSync(abs) };
}

function fileRows(file, opts, cwd) {
  const name = opts.rev ? `${file}@${opts.rev}` : file;
  const abs = resolve(cwd, file);
  if (opts.cleanRoom) {
    const room = openRoom([codeRoot(cwd), codeRoot(dirname(abs))]);
    const refusal = room.refusal || room.refuse(abs);
    if (refusal) return [refusal];
  }
  const got = opts.rev ? committed(abs, opts.rev) : fromDisk(abs);
  if (got.error) return [note(got.error)];
  if (got.missing) return [note(`${file}: ${opts.rev ? `not in ${opts.rev}` : 'not found'}`)];
  const lines = textOf(got.buf);
  if (!lines) return [note(`${name}: binary file`)];
  const total = lines.length;
  if (opts.count) return [{ loc: name, text: String(total) }];
  if (!total) return [note(`${name}: empty file`)];
  const wanted = opts.range === undefined ? { from: 1, to: total } : span(opts.range, total);
  if (!wanted) return [note(`q lines: --range '${opts.range}' is not A-B, A-, N or -N`)];
  const from = Math.max(1, wanted.from);
  if (from > total) return [note(`${name}: ${total} lines, none from ${from}`)];
  const end = Math.min(wanted.to, total);
  const to = opts.limit > 0 ? Math.min(end, from + opts.limit - 1) : end;
  const rows = [note(`${name}: lines ${from}-${to} of ${total}`)];
  for (let n = from; n <= to; n++) rows.push({ loc: String(n), text: lines[n - 1].replace(/\r$/, '').slice(0, MAX_LINE_CHARS) });
  if (end > to) rows.push(note(`… ${end - to} more lines (--range ${to + 1}-, or --limit 0 for all)`));
  return rows;
}

export function linesRows(args, cwd = process.cwd()) {
  const opts = parse(args);
  if (opts.error) return [note(opts.error)];
  if (!opts.files.length) return [note('usage: q lines <file…> [--rev <rev>] [--range A-B | A- | N | -N] [--count] [--limit N]')];
  return opts.files.flatMap((file) => fileRows(file, opts, cwd));
}
