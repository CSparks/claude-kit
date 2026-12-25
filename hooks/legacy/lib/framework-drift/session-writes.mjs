// framework-drift/session-writes.mjs — the files a session wrote with an Edit or Write tool, read from its transcript and from the
// transcripts of the subagents it ran (`<session>/subagents/*.jsonl` beside the main file).
//
//   sessionWrittenPaths(transcriptPath) -> Map of normalized absolute path (forward slashes, lower case) to its latest write,
//     { atMs, text }: atMs is null when any write of the path carries no time; text is what the latest one put there, '' when
//     the record does not say
//   normalPath(path) -> that form for one path
//
// Reads text only; an unreadable transcript gives an empty map.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const WRITE_TOOLS = new Set(['Edit', 'Write', 'MultiEdit', 'NotebookEdit']);
const FILE_KEY = '"file_path"';
const NOTEBOOK_KEY = '"notebook_path"';
const TRANSCRIPT_SUFFIX = /\.jsonl$/;

export const normalPath = (path) => resolve(String(path)).replace(/\\/g, '/').toLowerCase();

const writtenText = (input) => {
  const text = input.content ?? input.new_string ?? input.edits?.at(-1)?.new_string;
  return typeof text === 'string' ? text : '';
};

function writesIn(file) {
  let text;
  try { text = readFileSync(file, 'utf8'); } catch { return []; }
  const writes = [];
  for (const line of text.split('\n')) {
    if (!line.includes(FILE_KEY) && !line.includes(NOTEBOOK_KEY)) continue;
    let entry;
    try { entry = JSON.parse(line); } catch { continue; }
    const blocks = entry?.type === 'assistant' && Array.isArray(entry.message?.content) ? entry.message.content : [];
    for (const block of blocks) {
      if (block?.type !== 'tool_use' || !WRITE_TOOLS.has(block.name)) continue;
      const path = block.input?.file_path ?? block.input?.notebook_path;
      if (typeof path !== 'string' || !path) continue;
      const atMs = Date.parse(entry.timestamp);
      writes.push({ path: normalPath(path), atMs: Number.isFinite(atMs) ? atMs : null, text: writtenText(block.input) });
    }
  }
  return writes;
}

function subagentFiles(transcriptPath) {
  const dir = join(transcriptPath.replace(TRANSCRIPT_SUFFIX, ''), 'subagents');
  if (!existsSync(dir)) return [];
  try { return readdirSync(dir).filter((name) => name.endsWith('.jsonl')).map((name) => join(dir, name)); } catch { return []; }
}

export function sessionWrittenPaths(transcriptPath) {
  const latest = new Map();
  if (!transcriptPath) return latest;
  for (const { path, atMs, text } of [transcriptPath, ...subagentFiles(transcriptPath)].flatMap(writesIn)) {
    const held = latest.get(path);
    if (!held) latest.set(path, { atMs, text });
    else if (held.atMs === null || atMs === null) latest.set(path, { atMs: null, text: '' });
    else if (atMs >= held.atMs) latest.set(path, { atMs, text });
  }
  return latest;
}
