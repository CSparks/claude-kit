// reply-gates-run — the Stop-time gates a closing reply meets, run together on a draft reply (`q gates reply --draft <file>`),
// so every failure and its fix is known before the reply is sent. Each gate is the live Stop hook itself, started as a process
// by lib/gate-dry-run.mjs with the draft as the turn's last assistant message and the session's own transcript for the turn.
//
//   REPLY_GATES                            the Stop gate scripts judged, in the order their results are printed
//   runReplyGates({ reply, cwd, transcript, env }) -> Promise<{ blocks, notes, transcript }>
//       blocks/notes as gateVerdicts; `transcript` is the file the turn was read from, '' when none was found: the gates that
//       read the turn (landing alert, flush, request-capture, open-fault) then judge nothing and the caller says so

import { gateVerdicts, runDryGates } from './gate-dry-run.mjs';
import { currentTranscript, sessionOf } from './session-transcript.mjs';

export const REPLY_GATES = [
  'prose-ask-gate.mjs', 'land-alert.mjs', 'flush.mjs', 'request-gate.mjs', 'open-fault-dispatch.mjs',
  'bare-id-gate.mjs', 'red-test-dispatch.mjs', 'process-failure-dispatch.mjs', 'closing-reply-gate.mjs',
];

export const TURN_GATES = ['land-alert', 'flush', 'request-gate', 'open-fault-dispatch'];

export async function runReplyGates({ reply, cwd, transcript = currentTranscript(cwd), env = process.env }) {
  const payload = {
    hook_event_name: 'Stop',
    session_id: transcript ? sessionOf(transcript) : 'dry-run',
    transcript_path: transcript || undefined,
    cwd,
    stop_hook_active: false,
    last_assistant_message: reply,
  };
  const results = await runDryGates(REPLY_GATES, payload, { cwd, env });
  return { ...gateVerdicts(results), transcript };
}
