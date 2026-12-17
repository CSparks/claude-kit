// framework-drift/session-writes.mjs — the files a session wrote with an Edit or Write tool, read from its transcript and from the
// transcripts of the subagents it ran (`<session>/subagents/*.jsonl` beside the main file).
//
//   sessionWrittenPaths(transcriptPath) -> Set of normalized absolute paths (forward slashes, lower case)
//   normalPath(path) -> that form for one path
//
// Reads text only; an unreadable transcript gives an empty set.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const WRITE_TOOLS = new Set(['Edit', 'Write', 'MultiEdit', 'NotebookEdit']);
const FILE_KEY = '"file_path"';
const NOTEBOOK_KEY = '"notebook_path"';
const TRANSCRIPT_SUFFIX = /\.jsonl$/;

export const normalPath = (path) => resolve(String(path)).replace(/\\/g, '/').toLowerCase();

function writesIn(file) {
  let text;
  try { text = readFileSync(file, 'utf8'); } catch { return []; }
  const paths = [];
  for (const line of text.split('\n')) {
    if (!line.includes(FILE_KEY) && !line.includes(NOTEBOOK_KEY)) continue;
    let entry;
    try { entry = JSON.parse(line); } catch { continue; }
    const blocks = entry?.type === 'assistant' && Array.isArray(entry.message?.content) ? entry.message.content : [];
    for (const block of blocks) {
      if (block?.type !== 'tool_use' || !WRITE_TOOLS.has(block.name)) continue;
      const path = block.input?.file_path ?? block.input?.notebook_path;
      if (typeof path === 'string' && path) paths.push(path);
    }
  }
  return paths;
}

function subagentFiles(transcriptPath) {
  const dir = join(transcriptPath.replace(TRANSCRIPT_SUFFIX, ''), 'subagents');
  if (!existsSync(dir)) return [];
  try { return readdirSync(dir).filter((name) => name.endsWith('.jsonl')).map((name) => join(dir, name)); } catch { return []; }
}

export function sessionWrittenPaths(transcriptPath) {
  if (!transcriptPath) return new Set();
  return new Set([transcriptPath, ...subagentFiles(transcriptPath)].flatMap(writesIn).map(normalPath));
}
