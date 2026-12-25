// A shell command or node script that WRITES the .ai work store by hand (redirect, mv/rm/cp, sed -i, a
// PowerShell cmdlet, `node -e`, a heredoc or scratch script). The store changes through t, cap and rem;
// this is the shell twin of pre-write's `store-write` check.
//
//   shellStoreWrites(command, { readScript, shell }) -> every hit { path, hint, outsideTo?, from?, segment?, ambiguous?, ambiguity? }
//   shellStoreWrite(command, { readScript, shell }) -> the first hit no destination can lift, or null
//     shell ('bash' | 'powershell', shellOfTool of the hook payload): the escape rules that settle quoting; omitted, any escape before a quote is ambiguous
//   ambiguity (quoting that could not be split) = { reason, at, span, trigger }: the construct, where, its text, the write word found

import { FS_WRITE, readTempScript, scanAllShellWrites } from '../../lib/shell-write-scan.mjs';
import { ITEM_VERBS } from '../../lib/store-write-gate.mjs';

const ITEM_DIRS = 'tickets|decisions|questions|notes|epics|requests|inbox|resolved|reminders|red-by-design';
const STORE_PATH = new RegExp(`(?:\\.ai|projects[\\\\/][^\\\\/\\s"']+)[\\\\/](?:(${ITEM_DIRS})[\\\\/]|SESSION\\.md|agents\\.jsonl|uat-handoffs\\.jsonl|read-receipts\\.json|REGRESSIONS\\.md|SUPERSEDED\\.md)`, 'i');
const BUILT_PATH = new RegExp(`['"]\\.ai['"][\\s\\S]*['"](?:${ITEM_DIRS}|SESSION\\.md)['"]`, 'i');

const HINTS = {
  tickets: `t new | ${ITEM_VERBS.tickets}`,
  decisions: `t decide --file <draft.md> (new) | ${ITEM_VERBS.decisions}`,
  inbox: 'cap [type] "<text>" (capture) | t triage <inbox-file> [--type <t>] (promote and file the capture)',
  questions: `t question | ${ITEM_VERBS.questions}`,
  notes: `t note "<title>" | ${ITEM_VERBS.notes}`,
  epics: `t epic "<title>" | ${ITEM_VERBS.epics}`,
  requests: `t request "<title>" | ${ITEM_VERBS.requests}`,
  resolved: 'cap --done [type] "<text>"',
  reminders: 'rem add "<title>" --every <days>',
  'red-by-design': `t red-by-design add <test> --decided-by <id,...> --reason "<why>" | remove <test>`,
  uat: 't uat --run "<what he runs>" --do "<what to do in it>"',
  session: 't session "<text>" | --append | --replace --file <draft> | --fix "<old>" "<new>" | --drop "<text>"',
  other: 'the verb that owns this file (t, cap, rem); t move <id> <repo-path> moves an item between repos',
};

function hintFor(path) {
  const m = STORE_PATH.exec(path);
  if (!m) return HINTS.other;
  if (m[1]) return HINTS[m[1].toLowerCase()];
  if (/uat-handoffs/i.test(m[0])) return HINTS.uat;
  return /SESSION\.md/i.test(m[0]) ? HINTS.session : HINTS.other;
}

const hit = (path) => (STORE_PATH.test(path) ? { path, hint: hintFor(path) } : null);

function codeWrites(code) {
  if (!FS_WRITE.test(code)) return null;
  const named = STORE_PATH.exec(code);
  if (!named && !BUILT_PATH.test(code)) return null;
  return { path: named ? named[0] : '.ai/…', hint: named ? hintFor(named[0]) : HINTS.other };
}

const ambiguous = (ambiguity) => ({ path: '.ai/…', hint: HINTS.other, ambiguous: true, ambiguity });

/** Every hit of the command. A hit tagged `outsideTo` is a source operand of a proven cp: the gate drops it when that destination leaves every adopted repo. */
export function shellStoreWrites(command, { readScript = readTempScript, shell = '' } = {}) {
  return scanAllShellWrites(command, { hit, codeHit: codeWrites, readScript, shell, judgeMoveSources: true, exemptByDestination: true, ambiguous });
}

export function shellStoreWrite(command, options) {
  return shellStoreWrites(command, options).find((found) => !found.outsideTo) || null;
}
