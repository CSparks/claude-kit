// refused-habits — the read and write habits the gates refuse most, each with its replacement tool: the one home of the
// wording the orientation prints at start (lib/orient/notices.mjs), the reminder a running session gets after the same
// check refused it again (habit-reminder-notice.mjs, KIT-T1720), and the line that leads a subagent's repeat refusal,
// as a subagent gets no prompts (compat-core.mjs).
//
//   HABITS                      check id -> the habit's replacement, one clause
//   repeated(events, session)   -> [{ check, count }] the habit checks that refused this session's main thread twice or more
//   reminderLine({ check, count }) -> the line a prompt carries
//   subagentLead(events, { session, agent, check }) -> the line this subagent's refusal leads with, '' on its first by the
//       check, for the main thread and for a check with no habit; `events` are those recorded before this refusal

export const HABITS = {
  'one-file-search': 'one file or a line range: the Read tool, never cat/sed/head/tail/grep, saved logs too (search one: q code <text> --dir <file>); a file outside every repo passes when its path is written out',
  'store-grep': 'A .ai/ item: q show <id> [<id> ...]',
  'source-discovery': 'a folder or tree is q code <text> --path <dir>, never the Grep tool',
  'source-shell-write':'a new file you author, drafts included: the Write tool, never a heredoc or redirect (`target/` apart); edits: the Edit tool',
  'store-write': 'changing a .ai item: t notes <id> "<prose>" appends, t edit <id> --section <name> --file <draft> replaces, never Edit or Write',
  'registry-guard': 'a command naming the machine registry runs no script: read it with the Read tool, no heredoc beside its path (a script is a Write tool file)',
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

export function subagentLead(events, { session, agent, check }) {
  if (!agent || !(check in HABITS)) return '';
  const refusedBefore = events.some((e) => e.kind === 'block' && e.session === session && e.agent === agent && e.check === check);
  return refusedBefore ? `${HABITS[check]}.` : '';
}

export const reminderLine =({ check, count }) => `Refused ${count} times this session by ${check}. ${HABITS[check]}.`;
