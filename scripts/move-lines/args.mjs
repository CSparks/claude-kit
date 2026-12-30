// args.mjs — the command line of move-lines, as the shell gates read it (the command: rust/crates/kit-files/src/move_lines.rs).
//
//   parseRanges('1-10,20,30-35') -> [[1,10],[20,20],[30,35]]  (1-based, inclusive); throws on a malformed list
//   parseMoveLinesArgs(argv, cwd) -> { source, specs: [{ ranges, dest }], append, dryRun }
//     source and every dest are absolute paths resolved against `cwd` (an MSYS /d/x form read as d:/x); throws on a malformed line

import { resolve } from 'node:path';
import { toPath } from '../../hooks/lib/shell-segments.mjs';

const USAGE = 'usage: move-lines [--append] [--dry-run] <source> <ranges>=<dest> [<ranges>=<dest> ...]';
const RANGE = /^(\d+)(?:-(\d+))?$/;

export function parseRanges(text) {
  return String(text).split(',').map((part) => {
    const m = RANGE.exec(part.trim());
    if (!m) throw new Error(`bad line range '${part}': use N or N-M, comma separated`);
    const from = Number(m[1]);
    const to = m[2] === undefined ? from : Number(m[2]);
    if (from < 1 || to < from) throw new Error(`bad line range '${part}': lines count from 1 and the end is not before the start`);
    return [from, to];
  });
}

export function parseMoveLinesArgs(argv, cwd = process.cwd()) {
  const flags = new Set(argv.filter((a) => a === '--append' || a === '--dry-run'));
  const rest = argv.filter((a) => !flags.has(a));
  const [source, ...specTexts] = rest;
  if (!source || !specTexts.length) throw new Error(USAGE);
  const specs = specTexts.map((t) => {
    const at = t.indexOf('=');
    if (at < 1 || at === t.length - 1) throw new Error(`bad spec '${t}': use <ranges>=<dest>, e.g. 10-120=src/part.cpp`);
    return { ranges: parseRanges(t.slice(0, at)), dest: resolve(cwd, toPath(t.slice(at + 1))) };
  });
  return { source: resolve(cwd, toPath(source)), specs, append: flags.has('--append'), dryRun: flags.has('--dry-run') };
}
