// riders — hook scripts that run inside the launcher call of a hook every session already has wired (KIT-T1821).
//
// A Claude Code session reads its hook wiring once, at start. A script added to hooks.json later never runs in a session
// already open, however long it stays open. Every wired line is `compat-run.mjs <carrier>.mjs`, and compat-run loads the
// launcher from the published runtime on each call, so the launcher can run a rider after its carrier: the rider reaches every
// open session in every project with no restart. A rider is never listed in hooks.json (that would run it twice), and a stale
// line that still names one exits at once.
//
//   RIDERS                      -> { event, carrier, script, everyMs? }: `script` runs after `carrier` on `event`, at most once per `everyMs` on the machine
//   ridersFor(event, carrier)   -> the rider scripts that follow this carrier on this event, in order
//   dueNow(script, everyMs)     -> true when the script has not run in the last `everyMs`; records this run
//   isRider(script)             -> true for a script that only ever runs as a rider
//   mergeStdout(outputs)        -> the one stdout of several hooks
//   blockedContext(outputs)     -> rider text for stderr when the call blocks (stdout is ignored on exit 2)

import { mkdirSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { stateDir } from '../../lib/turn-state.mjs';

const WEB_UI_EVERY_MS = 10 * 1000;

export const RIDERS = [
  { event: 'SessionStart', carrier: 'orient.mjs', script: 'web-ui-ensure.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'web-ui-ensure.mjs', everyMs: WEB_UI_EVERY_MS },
  { event: 'PostToolUse', carrier: 'broken-crate-notice.mjs', script: 'web-ui-ensure.mjs', everyMs: WEB_UI_EVERY_MS },
  { event: 'Stop', carrier: 'flush.mjs', script: 'web-ui-ensure.mjs', everyMs: WEB_UI_EVERY_MS },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'asked-capture.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'uat-due-notice.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'capability-stale-notice.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'reply-shape-notice.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'habit-reminder-notice.mjs' },
  { event: 'UserPromptSubmit', carrier: 'capture-prompt.mjs', script: 'check-fault-notice.mjs' },
  { event: 'PostToolUse', carrier: 'broken-crate-notice.mjs', script: 'asked-capture.mjs' },
  { event: 'Stop', carrier: 'flush.mjs', script: 'asked-gate.mjs' },
  { event: 'Stop', carrier: 'flush.mjs', script: 'closing-reply-gate.mjs' },
  { event: 'Stop', carrier: 'flush.mjs', script: 'idle-stop-gate.mjs' },
  { event: 'SubagentStop', carrier: 'agent-roster.mjs', script: 'blocks-hit-check.mjs' },
];

export const ridersFor = (event, carrier) => RIDERS.filter((r) => r.event === event && r.carrier === carrier);

export const isRider = (script) => RIDERS.some((r) => r.script === script);

/** The machine-wide throttle of a rider: a stamp file under the turn-state dir, touched when the rider is let through. */
export function dueNow(script, everyMs, now = Date.now()) {
  const stamp = join(stateDir(), `rider-${script}.stamp`);
  try {
    if (now - statSync(stamp).mtimeMs < everyMs) return false;
    utimesSync(stamp, new Date(now), new Date(now));
  } catch {
    try {
      mkdirSync(stateDir(), { recursive: true });
      writeFileSync(stamp, '');
    } catch {
      /* an unwritable state dir lets the rider run every time */
    }
  }
  return true;
}

function parsed(text) {
  try {
    const value = JSON.parse(text);
    return value && typeof value === 'object' ? value : null;
  } catch {
    return null;
  }
}

const contextOf = (text) => parsed(text)?.hookSpecificOutput?.additionalContext ?? text;

/**
 * One stdout from several hooks' stdouts: context is joined in order, and every hook's user-facing `systemMessage` is kept.
 * JSON context objects become one object; plain text joins line by line, unless a systemMessage needs the JSON form.
 */
export function mergeStdout(outputs) {
  const present = outputs.map((o) => String(o || '')).filter((o) => o.trim());
  if (present.length < 2) return present[0] || '';
  const texts = present.map((o) => o.trim());
  const objects = texts.map(parsed);
  const systemMessage = objects.map((o) => o?.systemMessage).filter(Boolean).join('\n');
  const head = objects.find((o) => o?.hookSpecificOutput);
  if (!head || (!systemMessage && !objects.every((o) => o?.hookSpecificOutput))) return `${texts.map(contextOf).join('\n')}\n`;
  const additionalContext = texts.map((t, i) => (objects[i]?.hookSpecificOutput ? objects[i].hookSpecificOutput.additionalContext : objects[i]?.systemMessage ? '' : t)).filter(Boolean).join('\n');
  const merged = { ...head, hookSpecificOutput: { ...head.hookSpecificOutput, additionalContext } };
  if (systemMessage) merged.systemMessage = systemMessage;
  else delete merged.systemMessage;
  return `${JSON.stringify(merged)}\n`;
}

/** The rider context a blocking exit would otherwise lose: stdout is ignored on exit 2, stderr is what the model reads. */
export const blockedContext = (outputs) => outputs.map((o) => contextOf(String(o || '').trim())).filter(Boolean).join('\n');
