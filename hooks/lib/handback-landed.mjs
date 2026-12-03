// handback-landed.mjs — what the reconciler must verify before it names a step (KIT-T827).
//
//   resumable(row, sessionId)             -> can a SendMessage reach this agent: its transcript sits in the asking session's
//                                            subagent folder (or the roster row's outputFile belongs to that session); an
//                                            agent from an earlier session fails with "No transcript found for agent ID"
//   landedOnMain(root, ticket, sha)       -> is the landed commit an ancestor of HEAD and recorded in the ticket file
//                                            (so nothing is left to verify by hand)

import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { CHILD_OPTIONS } from '../../scripts/runtime-publish-guard.mjs';
import { ticketText } from './successor.mjs';
import { inSession } from './subagent-transcript.mjs';

const SHORT_SHA = 7;

export function resumable(row, sessionId) {
  if (!sessionId || !row) return false;
  const transcript = row.outputFile ? String(row.outputFile) : '';
  return (!!transcript && transcript.includes(sessionId) && existsSync(transcript)) || inSession(row, sessionId);
}

export function landedOnMain(root, ticket, sha) {
  if (!sha || !ticket) return false;
  const ancestor = spawnSync('git', ['-C', root, 'merge-base', '--is-ancestor', sha, 'HEAD'], { stdio: 'ignore', ...CHILD_OPTIONS });
  return ancestor.status === 0 && String(ticketText(root, ticket) || '').includes(sha.slice(0, SHORT_SHA));
}
