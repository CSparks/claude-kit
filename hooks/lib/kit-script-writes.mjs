// kit-script-writes.mjs — a file a published kit script wrote belongs to the session that ran the script (KIT-T2147).
// `node <runtime>/current/scripts/model-refresh.mjs` writes research/models-<date>.md into the registered kit checkout, which may
// not be the repo the call ran in; and any other session's shell call that overlapped it would credit the file to itself
// (shell-writes.mjs, credit by time window). A call that is only the script records the files the script is known to write
// (SCRIPT_OUTPUTS) with their mtime; a holder check then drops a holder's credit for such a file whose current mtime is that
// record. A later edit changes the mtime, so the hold stands; every other file in the call's window stays credited to both sessions.
//
//   loneKitScript(command, { start, shell }) -> the script name when the command is one `node <published kit script>` call (kit-runtime-script.mjs), else ''
//   scriptWrites(name, rel)                  -> true when that script is known to write `rel`
//   kitCheckout()                            -> the registered claude-kit checkout, '' when none
//   recordScriptAuthored(root, rel, session, mtimeMs)
//   scriptAuthors(root, rel, mtimeMs)        -> Set of sessions whose script call wrote `rel` as it stands at `mtimeMs`
//   authoredByOther(root, rel, session)      -> true when a script call of another session wrote `rel` as it stands now

import { realpathSync, statSync } from 'node:fs';
import { basename, join } from 'node:path';
import { commandName, fromCommandWord } from './command-lead.mjs';
import { isKitRuntimeScript } from './kit-runtime-script.mjs';
import { nodeScriptPath } from './node-args.mjs';
import { readRegistry } from './registry.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { segments, shellArgs } from './shell-segments.mjs';
import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';

const SLOT = 'script-authored';
const KIT_PROJECT = 'claude-kit';
const NODE = /^node$/i;
const RECORDS_MAX = 2000;

// The paths each published script writes outside the kit store: a file outside its list is never credited to the script's call.
const SCRIPT_OUTPUTS = {
  'model-refresh.mjs': [/^research\/models-\d{4}-\d{2}-\d{2}\.md$/],
};

/** The script's file name when the whole command is one `node <published kit script>` call, else ''. */
export function loneKitScript(command, { start = process.cwd(), shell = '' } = {}) {
  const text = String(command || '');
  const parts = segments(text, { shell });
  if (parts.ambiguous || parts.length !== 1) return '';
  const args = shellArgs(fromCommandWord(parts[0].text));
  if (!args.length || !NODE.test(commandName(args[0]))) return '';
  const script = nodeScriptPath(args.slice(1));
  return script && isKitRuntimeScript(script, commandCwd(text, start, { upto: 0, shell })) ? basename(script).toLowerCase() : '';
}

/** True when the published script `name` is known to write `rel` (repo-relative, POSIX). */
export const scriptWrites = (name, rel) => (SCRIPT_OUTPUTS[name] || []).some((pattern) => pattern.test(rel));

export function kitCheckout() {
  const registered = readRegistry().projects[KIT_PROJECT] || '';
  try {
    return registered ? realpathSync.native(registered) : '';
  } catch {
    return registered;
  }
}

export function recordScriptAuthored(root, rel, session, mtimeMs) {
  if (root && rel && session && mtimeMs) appendTurnRecord(root, SLOT, { p: rel, s: session, m: mtimeMs });
}

export function scriptAuthors(root, rel, mtimeMs) {
  return new Set(readTurnRecords(root, SLOT).slice(-RECORDS_MAX).filter((r) => r && r.p === rel && r.m === mtimeMs).map((r) => r.s));
}

export function authoredByOther(root, rel, session) {
  try {
    const authors = scriptAuthors(root, rel, statSync(join(root, rel)).mtimeMs);
    return authors.size > 0 && !authors.has(session);
  } catch {
    return false;
  }
}
