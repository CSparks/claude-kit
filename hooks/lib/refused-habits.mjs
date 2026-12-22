// refused-habits — the read and write habits the gates refuse most, each with its replacement tool: the one home of the
// wording the orientation prints at start (lib/orient/notices.mjs) and the reminder a running session gets after the
// same check refused it again (habit-reminder-notice.mjs, KIT-T1720).
//
//   HABITS                      check id -> the habit's replacement, one clause
//   repeated(events, session)   -> [{ check, count }] the habit checks that refused this session's main thread twice or more
//   reminderLine({ check, count }) -> the line a prompt carries

export const HABITS = {
  'one-file-search': 'one file or a line range: the Read tool, never cat/sed/head/tail/grep, saved logs too (search one: q code <text> --dir <file>)',
  'store-grep': 'A .ai/ item: q show <id> [<id> ...]',
  'source-shell-write': 'a new file you author, drafts included: the Write tool, never a heredoc or redirect; edits: the Edit tool',
};

const REPEATS_TOLD_FROM = 2;

export function repeated(events, session) {
  const counts = new Map();
  for (const e of events) {
    if (e.kind !== 'block' || e.session !== session || e.agent || !(e.check in HABITS)) continue;
    counts.set(e.check, (counts.get(e.check) || 0) + 1);
  }
  return [...counts].filter(([, count]) => count >= REPEATS_TOLD_FROM).map(([check, count]) => ({ check, count }));
}

export const reminderLine = ({ check, count }) => `Refused ${count} times this session by ${check}. ${HABITS[check]}.`;
