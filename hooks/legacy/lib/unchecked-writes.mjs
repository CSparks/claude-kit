// unchecked-writes.mjs — an Edit or Write whose pre-write was ended at its time limit lands unjudged (KIT-T2247). The
// launcher records the file here; commit-gate runs pre-write over the lines added to it since the commit HEAD was at
// then. Only a passing judgement of the file as it stands on disk clears the record: no later Edit, Write or
// confirmation does. A held file that got committed anyway (commit-gate itself ended) is judged at every later commit:
// one that includes it is refused while it fails, any other goes through with a warning line, and only a commit that
// includes it can end its record (KIT-T2254).
//
//   recordUnchecked(payload)                         -> the recorded file's path, '' when it lies in no repo
//   uncheckedRefusal({ root, paths, fromWorktree })  -> the text refusing a commit of `paths` (repo-relative), '' when none;
//                                                       writes the warnings for files outside `paths` to stdout

import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gitTry } from '../../lib/exec.mjs';
import { headCommit } from '../../lib/repo-fs.mjs';
import { subagentId } from '../../lib/subagent-id.mjs';
import { recordPredictedWrite, writerId } from '../../lib/tool-writes.mjs';
import { appendTurnRecord, readTurnRecords } from '../../lib/turn-state.mjs';

const SLOT = 'unchecked';
const PRE_WRITE = fileURLToPath(new URL('../../pre-write.mjs', import.meta.url));
// One deadline for all the judging of one commit, well inside commit-gate's own limit.
const JUDGE_MS = 60000;
const REFUSED = 2;
const CHECK_ID = /\(id: ([a-z0-9-]+)\)/g;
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
  // `e`: the file existed before this write; the checks of a new file read it at commit, when it always exists.
  // `h`: where HEAD was, the base its added lines are counted from; left out when unreadable, and the base is then HEAD.
  appendTurnRecord(root, SLOT, { p: rel, t: Date.now(), a: payload.agent_type || '', e: existsSync(file), h: headCommit(root) || undefined });
  // The file is still as it was before the write, so the prediction a finished pre-write leaves can be made here; the record
  // above holds the file whatever this releases.
  recordPredictedWrite(root, rel, file, toolInput, writerId(payload.session_id, subagentId(payload)));
  return rel;
}

// The records of each path no judgement has covered: Map of path -> the newest one, new when any of them was.
function pending(root) {
  const open = new Map();
  for (const r of readTurnRecords(root, SLOT)) {
    if (r.upTo === undefined) open.set(r.p, { ...r, e: r.e && open.get(r.p)?.e !== false, h: open.get(r.p)?.h ?? r.h });
    else if (open.has(r.p) && open.get(r.p).t <= r.upTo) open.delete(r.p);
  }
  return open;
}

const cover = (root, record) => appendTurnRecord(root, SLOT, { p: record.p, upTo: record.t });

// The paths a commit made since their record changed: they went in unjudged. git is asked once per base HEAD has left.
function committedSince(root, records) {
  const head = headCommit(root);
  const bases = new Set([...records.values()].map((r) => r.h).filter((h) => h && h !== head));
  const changed = new Map([...bases].map((h) => [h, new Set(gitTry(['diff', '--name-only', '--no-renames', h, 'HEAD'], root).out.split('\n'))]));
  return new Set([...records].filter(([rel, r]) => changed.get(r.h)?.has(rel)).map(([rel]) => rel));
}

// What has been added to `rel` since `from`: its content, the line count `from` holds and the added line numbers
// (null: every line). null when the commit holds no such file; throws when it holds one that cannot be read.
function addition(root, rel, fromWorktree, from = 'HEAD') {
  const staged = fromWorktree ? null : gitTry(['show', `:${rel}`], root);
  if (staged && !staged.ok) {
    if (gitTry(['ls-files', '--error-unmatch', '--', rel], root).ok) throw new Error(staged.out.trim() || 'git show failed');
    return null;
  }
  if (!staged && !existsSync(join(root, rel))) return null;
  const content = toLf(staged ? staged.out : readFileSync(join(root, rel), 'utf8'));
  const base = gitTry(['show', `${from}:${rel}`], root);
  if (!base.ok) return { content, baseLines: 0, lines: null };
  const diff = gitTry(['diff', '--no-ext-diff', '-U0', ...(fromWorktree ? [] : ['--cached']), from, '--', rel], root);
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
    input: JSON.stringify({ tool_name: 'Write', cwd: root, agent_type: record.a, tool_input: { file_path: join(root, rel), content }, replay: { baseLines, lines, existed: record.e } }),
  });
}

const onDisk = (root, rel, content) => existsSync(join(root, rel)) && toLf(readFileSync(join(root, rel), 'utf8')) === content;

// The checks a refusal names by their ids; its first line when it names none.
function failedChecks(stderr) {
  const ids = new Set([...String(stderr).matchAll(CHECK_ID)].map(([, id]) => id));
  return [...ids].join(', ') || String(stderr).trim().split('\n')[0];
}

// Judges one held file: { passed } with the content judged, else the refusal text as `full`, with `failed` naming the
// checks when a check refused it (absent when the judgement did not happen).
function verdict(root, rel, record, fromWorktree, deadline) {
  let added;
  try {
    added = addition(root, rel, fromWorktree, record.h);
  } catch (e) {
    return { full: [`  ${rel}: the file could not be read to check it (${e.message}).`] };
  }
  if (!added) return { passed: null };
  const addsNothing = added.lines && !added.lines.length;
  const run = addsNothing ? { status: 0 } : judge(root, rel, record, added, deadline - Date.now());
  if (run.status === 0) return { passed: added.content };
  if (run.status === REFUSED) return { failed: failedChecks(run.stderr), full: [`  ${rel}`, String(run.stderr).trimEnd()] };
  return { full: [`  ${rel}: the check did not finish this time (${run.error ? run.error.code : `exit ${run.status}`}); commit again.`] };
}

// A file this commit leaves out never stops it: one line per file, on the context a passing PreToolUse hook hands the agent.
function warn(lines) {
  if (!lines.length) return;
  process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext: lines.join('\n') } }));
}

export function uncheckedRefusal({ root, paths, fromWorktree }) {
  const open = pending(root);
  const deadline = Date.now() + JUDGE_MS;
  const slipped = committedSince(root, open);
  const others = [...open.keys()].filter((rel) => !paths.includes(rel));
  // A file deleted since has nothing left to judge, unless a commit still holds what went in unchecked.
  for (const rel of others) {
    if (!existsSync(join(root, rel)) && !(slipped.has(rel) && gitTry(['cat-file', '-e', `HEAD:${rel}`], root).ok)) cover(root, open.get(rel));
  }
  // The commit's own files are judged first: they alone can refuse it, and they alone end a record.
  const refused = paths.filter((rel) => open.has(rel)).flatMap((rel) => {
    const { passed, full = [] } = verdict(root, rel, open.get(rel), fromWorktree(rel), deadline);
    if (passed != null && onDisk(root, rel, passed)) cover(root, open.get(rel));
    return full;
  });
  warn(others.filter((rel) => slipped.has(rel) && existsSync(join(root, rel))).flatMap((rel) => {
    const { failed } = verdict(root, rel, open.get(rel), true, deadline);
    return failed ? [`WARN unchecked write: ${rel} was committed unchecked and fails ${failed}. Fix those lines with Edit and commit that file (KIT-T2254).`] : [];
  }));
  if (!refused.length) return '';
  return ['', 'BLOCKED: written while pre-write was ended at its time limit, so judged now and not passed (KIT-T2247).', '', ...refused,
    '', 'Fix each file with Edit or Write, then commit again.', ''].join('\n');
}
