// Reads the store's `YYYY-MM-DD HH:MM` (or `T`, or date-only) local stamp as a short label for a person:
// "Today 3:36 PM", "Yesterday 3:36 PM", "Dec 8, 3:36 PM", "Dec 8, 2025, 3:36 PM". A stamp it cannot read comes back as given.
// Authored as .mjs (with stamp.d.ts) so a node test imports the same code the page runs.

const STAMP = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2}))?/;

const startOfDay = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const dayGap = (a, b) => Math.round((startOfDay(a) - startOfDay(b)) / 86400000);

export function friendlyStamp(stamp, now = new Date(), locale = undefined) {
  const m = STAMP.exec(String(stamp || '').trim());
  if (!m) return String(stamp || '');
  const [, y, mo, d, h, mi] = m;
  const date = new Date(Number(y), Number(mo) - 1, Number(d), Number(h || 0), Number(mi || 0));
  if (Number.isNaN(date.getTime())) return String(stamp);
  const time = h === undefined ? '' : date.toLocaleTimeString(locale, { hour: 'numeric', minute: '2-digit' });
  const gap = dayGap(now, date);
  let day;
  if (gap === 0) day = 'Today';
  else if (gap === 1) day = 'Yesterday';
  else day = date.toLocaleDateString(locale, date.getFullYear() === now.getFullYear() ? { month: 'short', day: 'numeric' } : { month: 'short', day: 'numeric', year: 'numeric' });
  if (!time) return day;
  return gap === 0 || gap === 1 ? `${day} ${time}` : `${day}, ${time}`;
}
