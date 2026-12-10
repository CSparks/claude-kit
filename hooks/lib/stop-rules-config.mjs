// stop-rules-config — the .ai/config.yml knobs of the closing-reply, idle-stop and quiet-hours gates (KIT-T1888, KIT-T1889),
// flat keys read fail-open: closing_reply_max_words / _max_lines / _max_bullets, quiet_hours ("23:00-09:00", or off),
// quiet_hours_emergency (true|false), loop_rulings ([RDG-D024]). nowDate() reads CLAUDE_KIT_NOW (ISO or epoch ms) for tests.
//   closingLimits(root) quietHours(root) inQuietHours(hours, date) loopRulings(root) nowDate() QUIET_REASON

import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// The ceiling sits near the shortest fifth of the closing replies measured (KIT-T1888 Notes hold the census).
export const CLOSING_DEFAULTS = Object.freeze({ words: 120, lines: 8, bullets: 5, bulletWords: 30 });
export const QUIET_REASON = 'no questionnaire time: do the work that needs no feedback, decide reversible choices and record them, park the rest';
const QUIET_DEFAULT = '23:00-09:00';
const MINUTES_PER_HOUR = 60;
const HOURS_PER_DAY = 24;

function configText(root) {
  try { return readFileSync(join(root, '.ai', 'config.yml'), 'utf8'); } catch { return ''; }
}

const scalar = (text, key) => {
  const m = new RegExp(`^${key}:[ \\t]*["']?([^"'#\\r\\n]*?)["']?[ \\t]*(?:#.*)?\\r?$`, 'm').exec(text);
  return m ? m[1].trim() : '';
};

const positive = (value, fallback) => {
  const n = Number(value);
  return Number.isInteger(n) && n > 0 ? n : fallback;
};

export function closingLimits(root) {
  const text = configText(root);
  return {
    words: positive(scalar(text, 'closing_reply_max_words'), CLOSING_DEFAULTS.words),
    lines: positive(scalar(text, 'closing_reply_max_lines'), CLOSING_DEFAULTS.lines),
    bullets: positive(scalar(text, 'closing_reply_max_bullets'), CLOSING_DEFAULTS.bullets),
    bulletWords: CLOSING_DEFAULTS.bulletWords,
  };
}

const minutesOf = (hhmm) => {
  const m = /^(\d{1,2}):(\d{2})$/.exec(hhmm.trim());
  return m && Number(m[1]) < HOURS_PER_DAY && Number(m[2]) < MINUTES_PER_HOUR ? Number(m[1]) * MINUTES_PER_HOUR + Number(m[2]) : null;
};

export function quietHours(root) {
  const text = configText(root);
  const value = scalar(text, 'quiet_hours') || QUIET_DEFAULT;
  if (/^(?:off|none|false)$/i.test(value)) return null;
  const [from = '', to = ''] = value.split('-');
  const valid = minutesOf(from) !== null && minutesOf(to) !== null;
  const label = valid ? value : QUIET_DEFAULT;
  const [start, end] = label.split('-').map(minutesOf);
  return { start, end, label, emergency: !/^false$/i.test(scalar(text, 'quiet_hours_emergency')) };
}

export function inQuietHours(hours, date) {
  if (!hours) return false;
  const now = date.getHours() * MINUTES_PER_HOUR + date.getMinutes();
  return hours.start <= hours.end ? now >= hours.start && now < hours.end : now >= hours.start || now < hours.end;
}

export function loopRulings(root) {
  const m = /^loop_rulings:[ \t]*\[([^\]]*)\]/m.exec(configText(root));
  return m ? m[1].split(',').map((s) => s.trim().replace(/^["']|["']$/g, '')).filter(Boolean) : [];
}

export function nowDate() {
  const raw = process.env.CLAUDE_KIT_NOW || '';
  const parsed = /^\d+$/.test(raw) ? Number(raw) : Date.parse(raw);
  return Number.isFinite(parsed) ? new Date(parsed) : new Date();
}
