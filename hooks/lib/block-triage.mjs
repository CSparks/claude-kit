// The block-triage rule every gate block carries (KIT-T920, GG-D053): on ANY hook block the agent answers
// "process failure, kit bug, known kit bug with the fix in progress, or gate too strict?" in its next reply, before anything else;
// a message carrying a questionnaire is never that reply (KIT-D204), so the triage waits for the first reply after the dialog.
// One definition, appended by excludeFooter (most gates) and by triageFooter (gates that print no exclusion footer).
//
// The full rule (TRIAGE_LINE) prints until the session transcript shows it reached the agent once (a tool error or a
// Stop feedback message holding it); after that a block carries the one-line TRIAGE_SHORT. A hook with no transcript
// path in its payload always prints the full rule.
//
//   triageText(transcript)  -> TRIAGE_LINE or TRIAGE_SHORT for that session (the payload's transcript by default)
//   triageFooter()          -> the triage text as a footer
//   stripTriage(text)       -> text without either form

import { readFileSync } from 'node:fs';
import { hookTranscript } from './hook-transcript.mjs';

export const TRIAGE_ANSWERS = ['PROCESS FAILURE', 'KIT BUG', 'KNOWN KIT BUG, FIX IN PROGRESS', 'GATE TOO STRICT'];

const FULL_RULE_MARK = 'ticket the root cause and a prevention that stops the recurrence';
const STRICT_COMMAND = 'gate-strictness mark <check-id> stopped "<what reasonable work it stopped>"';

export const TRIAGE_LINE = `BLOCK TRIAGE (KIT-D154): in your next reply that carries no questionnaire say which of four this is (never above a questionnaire or its resend: that message holds only the decision, KIT-D204). PROCESS FAILURE (you broke a rule the gate enforces): ${FULL_RULE_MARK}, filed in the claude-kit store by default (KIT-D191: process failures are kit-level, never the session's project). A refusal that already stopped the act (a shell read or tree search refused before it ran) is still your process failure: find its root cause and build a prevention for future agents this turn (KIT-D194); join the open ticket for the same shape, or file one, and dispatch (a subagent reports it to its coordinator); a failure that reached the maintainer still gets a ticket and a fix agent. KIT BUG (the gate misfired, missed or printed too little): ticket it and dispatch the fix agent this turn (KIT-D145). KNOWN KIT BUG, FIX IN PROGRESS: name the open ticket id and the agent working it; no new ticket, no new dispatch. GATE TOO STRICT (the block stopped reasonable work): satisfy it as written, run \`${STRICT_COMMAND}\` so repeat offenders surface as loosen candidates (KIT-D190); never add an exclusion or route around it, and loosening goes to the maintainer first.`;

export const TRIAGE_SHORT = `BLOCK TRIAGE (KIT-D154): say first in your next reply with no questionnaire (KIT-D204) whether this is a PROCESS FAILURE (file it in the kit store), a KIT BUG, a KNOWN KIT BUG, FIX IN PROGRESS, or a GATE TOO STRICT (record it: \`${STRICT_COMMAND}\`; the full rule came with this session's first block). A refusal that already stopped an act that was your process failure still gets a prevention this turn: the open ticket for that shape or a new one, and a dispatch (a subagent tells its coordinator).`;

// A transcript entry the agent was shown: a user-role entry (a tool result or a hook's Stop feedback).
function shownEntry(line) {
  try {
    return JSON.parse(line)?.type === 'user';
  } catch {
    return false;
  }
}

function ruleShown(transcript) {
  if (!transcript) return false;
  try {
    const text = readFileSync(transcript, 'utf8');
    if (!text.includes(FULL_RULE_MARK)) return false;
    return text.split('\n').some((line) => line.includes(FULL_RULE_MARK) && shownEntry(line));
  } catch {
    return false;
  }
}

export const triageText = (transcript = hookTranscript()) => (ruleShown(transcript) ? TRIAGE_SHORT : TRIAGE_LINE);

export const triageFooter = () => `\n${triageText()}\n`;

export const stripTriage = (text) => String(text).replace(TRIAGE_LINE, '').replace(TRIAGE_SHORT, '');
