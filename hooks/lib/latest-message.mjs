// latest-message — the maintainer's newest message in a transcript, mid-turn ones included (KIT-T1892). Claude Code records a
// message he sends while a turn runs as an `attachment` entry of type `queued_command` (its text in `prompt`), not as a user
// entry, so a reader of user entries alone answers with an older message. Tool results, meta entries, compaction summaries,
// hook feedback and agent notices (lib/turn-text.mjs harnessText) are skipped.
//   latestMessage(file) -> { text, answered } | null
//     text      his newest message
//     answered  true when a turn has ended since it (a `turn_duration` entry follows it): a closing reply already went out
//   null when the file is unreadable or holds no message of his.

import { readFileSync } from 'node:fs';
import { harnessText } from './turn-text.mjs';

const TURN_END = 'turn_duration';
const QUEUED = 'queued_command';

const blockText = (content) => (typeof content === 'string' ? content : Array.isArray(content) ? content.filter((b) => b?.type === 'text').map((b) => b.text).join('\n') : '');

function messageOf(entry) {
  if (entry?.type === 'attachment' && entry.attachment?.type === QUEUED) return typeof entry.attachment.prompt === 'string' ? entry.attachment.prompt : '';
  if ((entry?.type || entry?.message?.role) !== 'user' || entry.isMeta === true || entry.isCompactSummary === true) return '';
  const content = entry.message?.content;
  if (Array.isArray(content) && content.some((b) => b?.type === 'tool_result')) return '';
  return blockText(content);
}

export function latestMessage(file) {
  let lines;
  try { lines = readFileSync(file, 'utf8').split('\n'); } catch { return null; }
  let answered = false;
  for (let i = lines.length - 1; i >= 0; i--) {
    let entry;
    try { entry = JSON.parse(lines[i]); } catch { continue; }
    if (entry?.type === 'system' && entry.subtype === TURN_END) { answered = true; continue; }
    const text = messageOf(entry).trim();
    if (text && !harnessText(text)) return { text, answered };
  }
  return null;
}
