// unchecked-writes.mjs — an Edit or Write whose pre-write was ended at its time limit lands unjudged (KIT-T2247). The
// launcher records the file here; commit-gate runs pre-write over the lines the commit adds to it. Only a passing
// judgement of the file as it stands on disk clears the record: no later Edit, Write or confirmation does.
//
//   recordUnchecked(payload)                         -> the recorded file's path, '' when it lies in no repo
//   uncheckedRefusal({ root, paths, fromWorktree })  -> the text refusing a commit of `paths` (repo-relative), '' when none

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gitTry } from './exec.mjs';
import { subagentId } from './subagent-id.mjs';
import { recordPredictedWrite, writerId } from './tool-writes.mjs';
import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';

const SLOT = 'unchecked';
const PRE_WRITE = fileURLToPath(new URL('../pre-write.mjs', import.meta.url));
// One deadline for all the judging of one commit, well inside commit-gate's own limit.
const JUDGE_MS = 60000;
const REFUSED = 2;
const HUNK = /^@@ -\S+ \+(\d+)(?:,(\d+))? @@/gm;
const toLf = (s) => s.replace(/\r\n/g, '\n');

// The repo holding `file` and the file's path in it, from the folders alone: the launcher may not wait on git here.
function placeOf(file) {
  const rest = [basename(file)];
  let dir = dirname(file);
  while (!existsSync(dir) && dirname(dir) !== dir) {
    rest.unshift(basename(dir));
    dir = dirname(dir);
  }
  dir = realpathSync.native(dir);
  while (!existsSync(join(dir, '.git'))) {
    if (dirname(dir) === dir) return null;
    rest.unshift(basename(dir));
    dir = dirname(dir);
  }
  return { root: dir, rel: rest.join('/') };
}

export function recordUnchecked(payload) {
  const toolInput = (payload && payload.tool_input) || {};
  const file = toolInput.file_path || '';
  const place = file ? placeOf(file) : null;
  if (!place) return '';
  const { root, rel } = place;
  appendTurnRecord(root, SLOT, { p: rel, t: Date.now(), a: payload.agent_type || '' });
  // The file is still as it was before the write, so the prediction a finished pre-write leaves can be made here; the record
  // above holds the file whatever this releases.
  recordPredictedWrite(root, rel, file, toolInput, writerId(payload.session_id, subagentId(payload)));
  return rel;
}

// The records of each path no judgement has covered: Map of path -> the newest one.
function pending(root) {
  const open = new Map();
  for (const r of readTurnRecords(root, SLOT)) {
    if (r.upTo === undefined) open.set(r.p, r);
    else if (open.has(r.p) && open.get(r.p).t <= r.upTo) open.delete(r.p);
  }
  return open;
}

// What the commit adds to `rel`: its content, the line count HEAD holds and the added line numbers (null: every line).
function addition(root, rel, fromWorktree) {
  const staged = fromWorktree ? null : gitTry(['show', `:${rel}`], root);
  if (staged && !staged.ok) return null;
  if (!staged && !existsSync(join(root, rel))) return null;
  const content = toLf(staged ? staged.out : readFileSync(join(root, rel), 'utf8'));
  const base = gitTry(['show', `HEAD:${rel}`], root);
  if (!base.ok) return { content, baseLines: 0, lines: null };
  const diff = gitTry(['diff', '--no-ext-diff', '-U0', ...(fromWorktree ? [] : ['--cached']), 'HEAD', '--', rel], root);
  const lines = diff.ok
    ? [...diff.out.matchAll(HUNK)].flatMap(([, from, count]) => Array.from({ length: Number(count ?? 1) }, (_, i) => Number(from) + i))
    : null;
  return { content, baseLines: toLf(base.out).split('\n').length, lines };
}

function judge(root, rel, record, { content, baseLines, lines }, timeout) {
  return spawnSync(process.execPath, [PRE_WRITE], {
    cwd: root,
    encoding: 'utf8',
    timeout: Math.max(1, timeout),
    input: JSON.stringify({ tool_name: 'Write', cwd: root, agent_type: record.a, tool_input: { file_path: join(root, rel), content }, replay: { baseLines, lines } }),
  });
}

const onDisk = (root, rel, content) => existsSync(join(root, rel)) && toLf(readFileSync(join(root, rel), 'utf8')) === content;

export function uncheckedRefusal({ root, paths, fromWorktree }) {
  const open = pending(root);
  const deadline = Date.now() + JUDGE_MS;
  const refused = [];
  for (const rel of paths.filter((p) => open.has(p))) {
    const added = addition(root, rel, fromWorktree(rel));
    if (!added) continue;
    const run = added.lines && !added.lines.length ? { status: 0 } : judge(root, rel, open.get(rel), added, deadline - Date.now());
    if (run.status === 0) {
      if (onDisk(root, rel, added.content)) appendTurnRecord(root, SLOT, { p: rel, upTo: open.get(rel).t });
    } else if (run.status === REFUSED) {
      refused.push(`  ${rel}`, String(run.stderr).trimEnd());
    } else {
      refused.push(`  ${rel}: the check did not finish this time (${run.error ? run.error.code : `exit ${run.status}`}); commit again.`);
    }
  }
  if (!refused.length) return '';
  return ['', 'BLOCKED: written while pre-write was ended at its time limit, so judged now and not passed (KIT-T2247).', '', ...refused,
    '', 'Fix each file with Edit or Write, then commit again.', ''].join('\n');
}
