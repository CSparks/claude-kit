// agent-gates-run — every dispatch gate run together on a draft Agent call (`q gates agent --draft <file.json>`), so each failure
// and its fix is known before the call. Each gate is the live PreToolUse hook itself, started as a process by
// lib/gate-dry-run.mjs; dispatch-guard already judges every dispatch check in one run, dispatch-label the label.
//
//   AGENT_GATES                                     the dispatch gate scripts judged
//   runAgentGates({ input, cwd, transcript, env })  -> Promise<{ blocks, notes, transcript }>
//       `input` is the call's { description, prompt, model, subagent_type }; blocks/notes as gateVerdicts. The difficulty check
//       is judged as enforced whatever the session's age (the live hook only warns a session older than the check), and the
//       session's own transcript names the parent model for the silent-inherit check

import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { gateVerdicts, runDryGates } from './gate-dry-run.mjs';
import { currentTranscript, sessionOf } from './session-transcript.mjs';

export const AGENT_GATES = ['dispatch-guard.mjs', 'dispatch-label.mjs'];

const ENFORCED_FROM_EPOCH = '1970-01-01T00:00:00Z';
const STUB_PREFIX = 'kit-dry-transcript-';

// A transcript that only dates the session, for a directory with none: the difficulty check reads its start.
function stubTranscript() {
  const dir = mkdtempSync(join(tmpdir(), STUB_PREFIX));
  const file = join(dir, 'dry-run.jsonl');
  writeFileSync(file, `${JSON.stringify({ type: 'user', timestamp: new Date().toISOString(), message: { role: 'user', content: 'dry run' } })}\n`);
  return { file, dispose: () => rmSync(dir, { recursive: true, force: true }) };
}

export async function runAgentGates({ input, cwd, transcript = currentTranscript(cwd), env = process.env }) {
  const stub = transcript ? null : stubTranscript();
  try {
    const path = transcript || stub.file;
    const payload = {
      hook_event_name: 'PreToolUse',
      tool_name: 'Agent',
      session_id: sessionOf(path),
      transcript_path: path,
      cwd,
      tool_input: input,
    };
    const results = await runDryGates(AGENT_GATES, payload, { cwd, env, extraEnv: { CLAUDE_KIT_DIFFICULTY_SINCE: ENFORCED_FROM_EPOCH } });
    return { ...gateVerdicts(results), transcript };
  } finally {
    stub?.dispose();
  }
}
