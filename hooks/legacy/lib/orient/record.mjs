// record.mjs — the plan-of-record gists in orientation (KIT-T071): SESSION.md, ROADMAP.md and the lineage line. Each
// shows its first lines inline and points at the file for the rest.
//
//   sessionGist(text, template) -> the first state lines of a SESSION.md: lines of the kit's template are skipped
//   sessionSection(ctx, sessionFile)
//   roadmapSection(ctx, roadmapFile)
//   lineageSection(ctx)

import { existsSync, readFileSync } from 'node:fs';
import { readLineage, sessionStale } from '../../../lib.mjs';
import { LINE_MAX, ROADMAP_GIST_LINES, SESSION_GIST_LINES, clip, head, lineCount } from './common.mjs';

const SESSION_TEMPLATE = new URL('../../../../project-template/.ai/SESSION.md', import.meta.url);
const SESSION_LINE_MAX = LINE_MAX * 3;
const PARTIAL_LINE_MIN = LINE_MAX / 2; // a clipped last line shorter than this says nothing; it is left out
const bytes = (s) => Buffer.byteLength(s, 'utf8');

const readTemplate = () => {
  try { return readFileSync(SESSION_TEMPLATE, 'utf8'); } catch { return ''; }
};

// `line` cut to at most `room` bytes, ending in "…" when cut.
function clipBytes(line, room) {
  if (bytes(line) <= room) return line;
  let cut = line.slice(0, room);
  while (cut && bytes(`${cut}…`) > room) cut = cut.slice(0, -1);
  return `${cut}…`;
}

/**
 * Up to SESSION_GIST_LINES lines of `text` that are neither blank nor a line of the kit's SESSION template (its
 * fixed heading, section titles and placeholders), in file order: the dated entries `t session` writes below the first
 * heading come first. The gist holds no more bytes than the file's first SESSION_GIST_LINES lines (each clipped to
 * SESSION_LINE_MAX), so a file with no template lines shows what it always did; the last line is clipped to the bytes
 * left.
 */
export function sessionGist(text, template) {
  const fixed = new Set(template.split('\n').map((l) => l.trim()).filter(Boolean));
  const lines = text.split('\n');
  const budget = bytes(lines.slice(0, SESSION_GIST_LINES).map((l) => clip(l, SESSION_LINE_MAX)).join('\n'));
  const shown = [];
  let used = 0;
  for (const line of lines) {
    if (shown.length >= SESSION_GIST_LINES) break;
    if (!line.trim() || fixed.has(line.trim())) continue;
    const room = budget - used - (shown.length ? 1 : 0);
    const row = clipBytes(clip(line, SESSION_LINE_MAX), room);
    if (row !== line && bytes(row) < PARTIAL_LINE_MIN) break;
    shown.push(row);
    used = budget - room + bytes(row);
  }
  return shown;
}

export function sessionSection({ out, root }, session) {
  if (!existsSync(session)) return;
  out.push('');
  // The stale notice is its own block ahead of the header, so the state lines stay in the SESSION.md block (KIT-T2060).
  const ss = sessionStale(root);
  if (ss.stale) out.push(`!! SESSION.md is STALE (${ss.sessionDays}d, older than the last commit) — reconcile it to the work below before trusting it.`);
  out.push('--- .ai/SESSION.md (last session\'s state: context, not orders; confer before acting on its next steps; flush: t session at every commit, landing, decision; first lines) ---');
  const gist = sessionGist(readFileSync(session, 'utf8'), readTemplate());
  if (gist.length) out.push(gist.join('\n'));
  const total = lineCount(session);
  if (total > gist.length) out.push(`  … (${total} lines total) — full: read .ai/SESSION.md`);
}

export function roadmapSection({ out }, roadmap) {
  if (!roadmap) return;
  out.push('');
  out.push('--- Plan-of-record (ROADMAP — current milestone) ---');
  out.push(head(roadmap, ROADMAP_GIST_LINES));
  const total = lineCount(roadmap);
  if (total > ROADMAP_GIST_LINES) out.push(`  … (${total} lines total) — full: head .ai/ROADMAP.md`);
}

export function lineageSection({ out, root }) {
  const lineage = readLineage(root);
  if (!lineage.length) return;
  const roles = [...new Set(lineage.map((l) => l.role).filter(Boolean))].sort().join(', ');
  out.push('');
  out.push(`--- Lineage (${lineage.length} relation(s)${roles ? ': ' + roles : ''}) — full: read .ai/lineage.yml ---`);
}
