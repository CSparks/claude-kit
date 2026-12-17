// Background shells that never exited (KIT-T455). A Bash `run_in_background` shell writes its
// output to `<tmp>/claude/<project folder>/<session>/tasks/<id>.output` (the folder is the project slug, or a hashed name
// found through the session id, KIT-T2015) and ends the file with
// `[exited with code N]` (or `[killed]` once TaskStop ends it); one with neither marker is still
// running or its owner is gone, and it sits in the maintainer's task list with a dead timer. Pure reads, fail-open.
//
//   orphanShells({ project, session?, ids?, minAgeMin?, commands?, now?, base? }) -> [{ id, ageMin, command, slugFolder }]
//   killable(list)                 -> the rows the shell kill may act on (slug-named folder only)
//   transcriptBase()               -> where session transcripts live, per project slug
//   shellCommands(transcriptPath)  -> Map<taskId, command> of the background shells a transcript started,
//                                     including a foreground call the harness moved to the background at its timeout
//   orphanLines(list)              -> ['ORPHAN SHELLS: <id> <age> <first 80 chars of command> | <owner>', ...]
//   (hooks/orphan-verify.mjs drops the rows whose shell is provably gone and names the process of the rest)
//   projectSlug(root)              -> the harness's directory name for a project root
//
// CLAUDE_KIT_TASKS_BASE overrides `<tmp>/claude`, CLAUDE_KIT_TRANSCRIPTS_BASE `~/.claude/projects` (tests). Check id: orphan-shells.

import { closeSync, existsSync, openSync, readFileSync, readSync, readdirSync, statSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { pathExcluded, excludeFooter } from './lib.mjs';

export const CHECK_ID = 'orphan-shells';
export const ORPHAN_AGE_MIN = 30;
const SHELL_OUTPUT = /^(b[a-z0-9]{5,12})\.output$/;
const END_MARKS = ['[exited with code', '[killed]'];
const TAIL_BYTES = 512;
const COMMAND_CLIP = 80;
const MS_PER_MIN = 60000;
const TASK_ID = /\bID:\s*([a-z0-9]+)/;
const MOVED_TO_BACKGROUND = /moved to the background \(ID:\s*([a-z0-9]+)\)/;

export const projectSlug = (root) => String(root).replace(/[^A-Za-z0-9-]/g, '-');
const baseDir = () => process.env.CLAUDE_KIT_TASKS_BASE || join(tmpdir(), 'claude');
export const transcriptBase = () => process.env.CLAUDE_KIT_TRANSCRIPTS_BASE || join(homedir(), '.claude', 'projects');

/** True when a task output file carries its end marker: the task finished, its content can no longer change. */
export function exited(file) {
  const size = statSync(file).size;
  const fd = openSync(file, 'r');
  try {
    const len = Math.min(size, TAIL_BYTES);
    const buf = Buffer.alloc(len);
    readSync(fd, buf, 0, len, size - len);
    const tail = buf.toString('utf8');
    return END_MARKS.some((mark) => tail.includes(mark));
  } finally {
    closeSync(fd);
  }
}

const children = (dir) => {
  try { return readdirSync(dir); } catch { return []; }
};

// The session folders of a project: under its slug-named folder, and under any other project folder (the harness's
// hashed one) that holds a folder named exactly by the session id, or for a project-wide list by one of the project's own
// session transcripts. A session id is unique, so no other session's folder is ever read.
function sessionDirs(project, session) {
  const base = baseDir();
  const ours = session ? (s) => s === session : (s) => existsSync(join(transcriptBase(), project, `${s}.jsonl`));
  const named = (session ? [session] : children(join(base, project))).map((s) => ({ dir: join(base, project, s, 'tasks'), slugFolder: true }));
  const hashed = children(base).filter((p) => p !== project)
    .flatMap((p) => children(join(base, p)).filter(ours).map((s) => ({ dir: join(base, p, s, 'tasks'), slugFolder: false })));
  return [...named, ...hashed];
}

/** Never-exited background shells of a project (or one session); `ids` restricts to those task ids. */
export function orphanShells({ project, session, ids, minAgeMin = 0, commands = new Map(), now = Date.now(), skip = () => false }) {
  const out = [];
  for (const { dir, slugFolder } of sessionDirs(project, session)) {
    let names;
    try { names = readdirSync(dir); } catch { continue; }
    for (const name of names) {
      const id = SHELL_OUTPUT.exec(name)?.[1];
      if (!id || (ids && !ids.includes(id)) || skip(id)) continue;
      try {
        const file = join(dir, name);
        const st = statSync(file);
        const started = Math.min(st.birthtimeMs || st.mtimeMs, st.mtimeMs);
        const ageMin = Math.floor((now - started) / MS_PER_MIN);
        if (ageMin < minAgeMin || exited(file)) continue;
        out.push({ id, ageMin, command: commands.get(id) || '(command unknown)', session: basename(dirname(dir)), tasksDir: dir, file, slugFolder });
      } catch { /* vanished or unreadable — skip */ }
    }
  }
  return out.sort((a, b) => b.ageMin - a.ageMin);
}

const textOf = (content) => (typeof content === 'string' ? content
  : Array.isArray(content) ? content.map((b) => (typeof b?.text === 'string' ? b.text : '')).join('\n') : '');

/** Task id -> command for every background shell the transcript started. */
export function shellCommands(transcriptPath) {
  const byToolUse = new Map();
  const byTask = new Map();
  let lines;
  try { lines = readFileSync(transcriptPath, 'utf8').split('\n'); } catch { return byTask; }
  for (const line of lines) {
    let entry;
    try { entry = JSON.parse(line); } catch { continue; }
    const content = entry?.message?.content;
    if (!Array.isArray(content)) continue;
    for (const block of content) {
      if (block?.type === 'tool_use' && block.name === 'Bash') byToolUse.set(block.id, { command: String(block.input?.command || ''), background: !!block.input?.run_in_background });
      if (block?.type === 'tool_result' && byToolUse.has(block.tool_use_id)) {
        const use = byToolUse.get(block.tool_use_id);
        const text = textOf(block.content);
        const task = entry.toolUseResult?.backgroundTaskId || (use.background ? TASK_ID : MOVED_TO_BACKGROUND).exec(text)?.[1];
        if (task) byTask.set(task, use.command);
      }
    }
  }
  return byTask;
}

// A row verifyOrphans checked names its process; one it could not check says so and names its output file.
const ownerOf = (o) => {
  if (o.pid) return ` | pid ${o.pid} (parent ${o.ppid}), session ${o.session}, ${String(o.cmdline).replace(/\s+/g, ' ').slice(0, COMMAND_CLIP)}`;
  return o.unverified ? ` | unverified: no pid known, session ${o.session}, output ${o.file}` : '';
};

export const orphanLines = (list) => list.map((o) => `ORPHAN SHELLS: ${o.id} ${o.ageMin}m ${o.command.replace(/\s+/g, ' ').trim().slice(0, COMMAND_CLIP)}${ownerOf(o)}`);

/**
 * The rows the shell kill may act on: those from the slug-named folder only. The kill finds a shell by its command text in
 * the machine's process table; this harness's shells carry no command text, so a row found under a hashed folder is
 * reported, never killed.
 */
export const killable = (list) => list.filter((o) => o.slugFolder);

/** Predicate for orphanShells: a task id the project excluded under the orphan-shells check. */
export const excludedIds = (root) => (id) => pathExcluded(root, CHECK_ID, `${id}.output`);

/** Orphan shells the subagent behind SubagentStop payload `p` started and never closed. */
export function subagentOrphans(p, root) {
  const commands = shellCommands(String(p.agent_transcript_path || p.agentTranscriptPath || ''));
  if (!commands.size) return [];
  return orphanShells({ project: projectSlug(p.cwd || root), session: p.session_id, ids: [...commands.keys()], commands, skip: excludedIds(root) });
}

/** The Stop-nag text for `list`, with the exclusion footer. */
export const nagText = (list) => `⚠ ${list.length} background shell(s) never exited — stop them (TaskStop) so they leave the task list:
${orphanLines(list).map((l) => '  ' + l).join('\n')}
${excludeFooter(CHECK_ID)}`;
