#!/usr/bin/env node
// move-lines.mjs — the sanctioned way to move EXISTING lines of a source file into other files (KIT-T1155).
// Source changes go through Edit and Write, which run the pre-write checks; retyping 900 lines of a split through them
// invites typos. This kit verb moves lines verbatim instead and proves it: it re-reads every file it wrote and checks
// that the lines of the source before equal the lines of the source after plus every moved line (an empty sorted line diff).
//
//   node scripts/move-lines.mjs [--append] [--dry-run] [--remove-empty] <source> <ranges>=<dest> [<ranges>=<dest> ...]
//     <ranges>  1-based inclusive line numbers of the source: `10-120`, `5`, `10-20,40-45` (kept in the order given)
//     <dest>    a file to create (parent directories are made); with --append an existing file takes the lines at its end
//     --dry-run print the plan and the counts, write nothing
//     --remove-empty  delete the source when the move leaves it no line (without it the file stays, empty). Only a source
//                     whose content is committed or accounted for by this session's writes is deleted (move-lines/claim.mjs)
//
// Refuses (move-lines/guard.mjs): a source or destination outside the git root, not a source path, behind a symlink, or a
// hook, config or settings file; a source git does not track (unless an Edit or Write tool left it as it is). Also: a
// destination that exists (without --append), overlapping ranges, a range past the end, a result over the hard
// file-length limit (hooks/lib/limits.mjs). The moved lines carry no header: add includes or imports with Edit afterwards,
// which judges the new file. The shell gates treat a call that passes the guard as a kit verb (hooks/lib/move-lines-call.mjs),
// and the accepted-writes ledger takes the files it wrote, so shell-call attribution does not blame the call for them;
// the call's hook makes a file the calling session's only from the record the verb keeps of it (hooks/lib/move-records.mjs).
// Exit 0 done, 1 refused or proof failed (every file put back).

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileLengthVerdict } from '../hooks/lib/limits.mjs';
import { recordMoves } from '../hooks/lib/move-records.mjs';
import { isMain } from './is-main.mjs';
import { parseMoveLinesArgs } from './move-lines/args.mjs';
import { both, claimants, moveRecord } from './move-lines/claim.mjs';
import { creditMove, moveLinesProblem, realTarget } from './move-lines/guard.mjs';
import { joinLines, planMoves, sortedDiff, splitLines } from './move-lines/plan.mjs';

const DIFF_SHOWN = 10;

function destPlan(dest, movedLines, sourceEol, append) {
  if (!existsSync(dest)) return { dest, before: [], read: null, text: joinLines(movedLines, sourceEol, true), created: true };
  if (!append) throw new Error(`${dest} exists: pass --append to add the lines at its end`);
  const read = readFileSync(dest);
  const old = splitLines(read.toString('utf8'));
  return { dest, before: old.lines, read, text: joinLines([...old.lines, ...movedLines], old.eol, true), created: false };
}

function lengthProblems(plans, source, sourceLines, keptCount) {
  const entries = [...plans.map((p) => [p.dest, p.before.length, splitLines(p.text).lines.length]), [source, sourceLines, keptCount]];
  return entries.filter(([, before, after]) => fileLengthVerdict(before, after) === 'block')
    .map(([path, , after]) => `${path} would be ${after} lines, over the hard limit: split it finer`);
}

export function verify(sourceBefore, sourceAfterPath, plans, movedAll) {
  const after = splitLines(readFileSync(sourceAfterPath, 'utf8')).lines;
  const diff = sortedDiff(sourceBefore, [...after, ...movedAll]);
  if (diff.length) return `sorted line diff is not empty (${diff.length} lines): ${diff.slice(0, DIFF_SHOWN).join(' | ')}`;
  for (const p of plans) {
    const got = splitLines(readFileSync(p.dest, 'utf8')).lines;
    if (p.before.some((line, i) => got[i] !== line)) return `${p.dest}: existing lines changed`;
  }
  return '';
}

// Whose each file of the move is: the source by its content, a destination by its own and the source's together. A
// content that cannot be judged is nobody's. `at` is the path as the file system spells it, taken while the file exists.
function claimsOf(files, session) {
  const judged = files.map(({ path, bytes }) => {
    const at = realTarget(path) ?? path;
    try { return { path, at, bytes, by: claimants(at, bytes, session) }; } catch { return { path, at, bytes, by: null }; }
  });
  return judged.map((file, i) => (i ? { ...file, by: both(judged[0].by, file.by) } : file));
}

export function moveLines(argv, { out = process.stdout, err = process.stderr, cwd = process.cwd(), env = process.env, beforeWrite = () => {} } = {}) {
  let args;
  try { args = parseMoveLinesArgs(argv, cwd); } catch (e) { err.write(`move-lines: ${e.message}\n`); return 1; }
  const { source, specs, append, dryRun, removeEmpty } = args;
  const problem = moveLinesProblem({ source, dests: specs.map((s) => s.dest), cwd });
  if (problem) { err.write(`move-lines: refused, nothing written: ${problem}\n`); return 1; }
  const sourceRead = readFileSync(source);
  const sourceText = sourceRead.toString('utf8');
  const { lines, eol } = splitLines(sourceText);
  let plans;
  let carve;
  try {
    if (specs.some((s) => s.dest === source)) throw new Error('a destination is the source itself');
    carve = planMoves(lines, specs);
    plans = [...carve.moved].map(([dest, moved]) => destPlan(dest, moved, eol, append));
    const problems = lengthProblems(plans, source, lines.length, carve.kept.length);
    if (problems.length) throw new Error(problems.join('\n  '));
  } catch (e) { err.write(`move-lines: refused, nothing written: ${e.message}\n`); return 1; }
  const movedAll = [...carve.moved.values()].flat();
  const summary = [`${source}: ${lines.length} -> ${carve.kept.length} lines`, ...plans.map((p) => `${p.dest}: ${p.before.length} -> ${splitLines(p.text).lines.length} lines (${p.created ? 'created' : 'appended'})`)];
  if (dryRun) { out.write(`move-lines (dry run, nothing written)\n  ${summary.join('\n  ')}\n`); return 0; }

  // Judged on the bytes read, then every file is looked at once more: a change since the read writes nothing.
  const session = env.CLAUDE_CODE_SESSION_ID || env.CLAUDE_SESSION_ID || '';
  const read = [{ path: source, bytes: sourceRead }, ...plans.map((p) => ({ path: p.dest, bytes: p.read }))];
  const claims = claimsOf(read, session);
  beforeWrite();
  const changed = read.find(({ path, bytes }) => (existsSync(path) ? !bytes?.equals(readFileSync(path)) : bytes !== null));
  if (changed) { err.write(`move-lines: refused, nothing written: ${changed.path} changed while the move was being planned; run it again\n`); return 1; }

  const originals = plans.map((p) => ({ dest: p.dest, existed: !p.created, text: p.created ? '' : readFileSync(p.dest, 'utf8') }));
  const restore = () => {
    for (const o of originals) { if (o.existed) writeFileSync(o.dest, o.text); else rmSync(o.dest, { force: true }); }
    writeFileSync(source, sourceText);
  };
  try {
    for (const p of plans) { mkdirSync(dirname(p.dest), { recursive: true }); writeFileSync(p.dest, p.text); }
    writeFileSync(source, joinLines(carve.kept, eol, sourceText.endsWith('\n')));
    const failure = verify(lines, source, plans, movedAll);
    if (failure) { restore(); err.write(`move-lines: verbatim proof failed, every file put back: ${failure}\n`); return 1; }
  } catch (e) { restore(); err.write(`move-lines: ${e.message}; every file put back\n`); return 1; }
  if (!carve.kept.length) {
    const remove = removeEmpty && claims[0].by !== null;
    if (remove) rmSync(source);
    if (remove) summary.push(`${source}: removed (no line left); stage the removal with git add or git rm`);
    else if (removeEmpty) summary.push(`${source}: left empty, NOT removed: what it held is neither committed (HEAD) nor accounted for by this session's writes, so another writer may own it`);
    else summary.push(`${source}: left empty (--remove-empty removes it)`);
  }
  creditMove({ files: claims.map((c) => c.path) });
  recordMoves(session, claims.map(({ path, at, bytes, by }) => moveRecord(at, { read: bytes, wrote: existsSync(path) ? readFileSync(path) : null, by })).filter(Boolean));
  out.write(`move-lines: moved ${movedAll.length} lines verbatim\n  ${summary.join('\n  ')}\n  proof: sorted line diff of the source before against the source after plus the moved lines is empty (${lines.length} lines)\n`);
  return 0;
}

if (isMain(import.meta.url)) process.exit(moveLines(process.argv.slice(2)));
