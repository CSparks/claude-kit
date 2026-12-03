// hook-transcript — the transcript of the agent whose hook payload this process read (lib/stdin.mjs payload() records
// it). Lets a shared message helper ask what that agent has already been shown without a payload argument. A
// subagent's payload names the main session transcript; its own lines live in
// `<session transcript minus .jsonl>/subagents/agent-<id>.jsonl`, so that file is the one recorded for it.
//
//   noteTranscript(payload)  records the agent's transcript path ('' when the payload names none)
//   hookTranscript()         -> the recorded path, or ''

import { basename, join } from 'node:path';
import { subagentId } from './subagent-id.mjs';

const SIDECHAIN_FILE = /^agent-.+\.jsonl$/i;

let current = '';

export function agentTranscript(p) {
  const main = typeof p?.transcript_path === 'string' ? p.transcript_path : '';
  const id = subagentId(p);
  if (!main || !id || SIDECHAIN_FILE.test(basename(main.replace(/\\/g, '/')))) return main;
  return join(main.replace(/\.jsonl$/i, ''), 'subagents', `agent-${id}.jsonl`);
}

export function noteTranscript(p) {
  current = agentTranscript(p);
}

export const hookTranscript = () => current;
