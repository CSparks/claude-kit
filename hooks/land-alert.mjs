#!/usr/bin/env node
// Stop — the LANDING ALERT ratchet (KIT-T021; KIT-D017's loop, pairs with KIT-T019).
//
// A rigid, structural part of the loop: whenever real work LANDS, the maintainer is ALWAYS
// alerted — never silent. "Lands" = a commit this turn (and, once pushed, that it's pushed/
// building, distinct from merely committed-local). The alert states WHAT landed, the TICKET it
// cites, and a LINK (the remote commit url). Like the commit-gate, this is enforced, not memory:
// every assistant turn ends at Stop, so we manufacture the choke point here — if work landed this
// turn and the reply doesn't already carry the landing receipt, block the stop ONCE with the
// alert. The burden flips from "remember to announce the landing" to "clear the gate".
//
// Loop-proof + once-per-landing: `stop_hook_active` (already nudged this stop) → allow; a marker
// keyed on the landed { head, pushed } state dedups so the SAME landing never re-alerts — but a
// STATE CHANGE (local commit → pushed/building) is a fresh landing worth its own alert. That is
// what distinguishes "pushed (building)" from "committed (not pushed)" across turns.
//
// A landing whose commits change a source file named in an open bug ticket (priority high or critical, or "crash" in the title:
// lib/open-bugs-reaching.mjs, KIT-T1759; a file changed only by a version constant's value is no change, KIT-T1770) is blocked until each such bug is fixed or the reply carries
// `[open-bug-waived: <id> "<his words>"]`; [no-alert:] and [no-test:] do not waive it. A reply that offers nothing to try and ends in a
// valid [no-test: <reason>] hands nothing over (lib/open-bug-handover.mjs, KIT-T1817): it passes once it tells him the bug is open.
//
// Runs LAST on Stop (after sync-data pushes), so it observes the post-push state. FAIL-OPEN on
// every error: an alert hook must never wedge a session (the hook contract) → exit 0.

import { existsSync } from 'node:fs';
import { parseTranscript } from './lib/turn-transcript.mjs';
import { namedInReply, unannouncedIn } from './lib/announced-landings.mjs';
import { missedListed } from './lib/listed-unnamed.mjs';
import { triageFooter } from './lib/block-triage.mjs';
import { LAND_SLOT, isPushed, landedThisTurn } from './lib/landed-commits.mjs';
import { FILL_LINE, commitLine } from './lib/receipt-lines.mjs';
import { openBugsReaching, waivedIn, waiverForm } from './lib/open-bugs-reaching.mjs';
import { UAT_LEADS, UAT_LINE, stillBlocking } from './lib/open-bug-handover.mjs';
import { checkFault } from './lib/check-fault.mjs';
import {
  gitRoot, adopted, payload, git, remoteCommitUrl, readTurnState, writeTurnState,
} from './lib.mjs';

// Cap how many landed commits we enumerate, so a turn that lands a long series stays one screen;
// the rest collapse to a "+N more" tail.
const MAX_LISTED = 12;

// The reply already told the maintainer the work landed → the alert is satisfied (the release
// valve, mirroring request-gate's RECEIPT). Any of: a landing verb (landed/pushed/deployed/live/
// shipped/committed), a short sha (7-40 hex), a commit-url, or an explicit [no-alert: reason].
const LANDED_RECEIPT = new RegExp(
  String.raw`\[no-?alert\b` +
    String.raw`|\b(?:landed|pushed|deployed|shipped|published|went live|is live|now live)\b` +
    String.raw`|\bcommit(?:ted|s)?\b[^\n]*\b[0-9a-f]{7,40}\b` +
    String.raw`|/commit/[0-9a-f]{7,40}\b` +
    String.raw`|\b[0-9a-f]{7,40}\b[^\n]*\b(?:landed|pushed|deployed|shipped|committed)\b`,
  'i',
);

// WHAT CAN BE UAT'd — the maintainer's standing rule (KIT-T099, sharpened by KIT-D045): a turn that
// lands work must end by telling the maintainer what THEY can try as a user (the app/preview to
// open, the CLI to run and read) — automated suites are Claude's own loop, cited only as
// already-run evidence, never assigned to the maintainer. Cleared by a UAT line, a test verb
// (test/verify/repro), a runner/command mention (cargo, npm, pytest, race_sim, … — as evidence),
// "N passed", an explicit "nothing to test", or "[no-test: <reason>]". Absent → the landing
// reply never said what to try. ([no-alert:] still suppresses the whole gate.)
const TEST_RECEIPT = new RegExp(
  String.raw`\[no-?(?:test|alert)\b` +
    String.raw`|\bUAT\b` +
    String.raw`|\bto try\b` +
    String.raw`|\bnothing to test\b` +
    String.raw`|\bcan be tested\b` +
    String.raw`|\b(?:tested?|verif(?:y|ied|ies))\b` +
    String.raw`|\brepro(?:duce|duced|s)?\b` +
    String.raw`|\b(?:cargo|npm|pnpm|yarn|pytest|jest|vitest|mocha|gradle|maven|go test|make|race_sim|geom_lint|preview)\b` +
    String.raw`|\b\d+\s+passed\b`,
  'i',
);

main().catch((e) => {
  checkFault('land-alert', 'landing-alert', e);
  process.exit(0);
});

async function main() {
  const p = await payload();
  if (p.stop_hook_active) process.exit(0); // already nudged this stop — never loop
  const root = gitRoot();
  if (!adopted(root)) process.exit(0);

  const tx = p.transcript_path;
  if (!tx || !existsSync(tx)) process.exit(0); // can't bound the turn — stay silent (fail-open)
  const { turnStartMs, lastAssistant } = parseTranscript(tx);
  if (!turnStartMs) process.exit(0);

  const reply = closingReply(p, lastAssistant);
  const listed = missedListed(root, p.session_id, tx, reply);
  const alert = turnAlert(root, tx, turnStartMs, reply) + listed.alert;
  if (!alert) process.exit(0);
  listed.record();
  process.stderr.write(alert + triageFooter());
  process.exit(2); // block-once (rigid) — the same ratchet as request-gate / flush
}

// The alert on what was committed this turn; '' when there is nothing to hold the stop for.
function turnAlert(root, tx, turnStartMs, reply) {
  const landed = unannouncedIn(tx, landedThisTurn(root, turnStartMs));
  if (!landed.length) return ''; // nothing landed, or every landing already named by sha — silent

  const head = git(['-C', root, 'rev-parse', 'HEAD']).trim();
  const pushed = isPushed(root);
  // Dedup: the SAME (head, pushed) landing alerts once. A later turn that pushes the same head
  // flips `pushed` false→true, which is a NEW state → a fresh "now pushed/building" alert.
  if (alreadyAlerted(root, head, pushed)) return '';

  // Satisfied only when the reply BOTH announces the landing AND says what can be tested
  // (KIT-T099 — the maintainer must always know what can be tested). Either missing → nag once.
  const hasLanding = LANDED_RECEIPT.test(reply) || namedInReply(landed, reply).length > 0;
  const hasTest = TEST_RECEIPT.test(reply) || UAT_LINE.test(reply);
  const listing = { listed: landed.map((c) => c.sha), turnStartMs, at: Date.now() };
  const openBugs = unwaivedBugs(root, landed, reply);
  if (hasLanding && hasTest && !openBugs.length) {
    recordAlerted(root, head, pushed, listing);
    return '';
  }

  if (!openBugs.length || !hasLanding || !hasTest) recordAlerted(root, head, pushed, listing);
  return renderAlert(root, landed, pushed, hasLanding, hasTest, openBugs);
}

// Open crash or high bugs whose ticket text names a source file this landing changed (KIT-T1759) that the reply neither waives nor
// handles: a reply that hands nothing over passes once it tells him the bug is open (`why`, KIT-T1817); fail-open.
function unwaivedBugs(root, landed, reply) {
  try {
    return openBugsReaching(root, landed.map((c) => c.sha))
      .filter((b) => !waivedIn(reply, b.id))
      .map((b) => ({ ...b, why: stillBlocking(reply, b, landed.map((c) => c.subject).join(' ')) }))
      .filter((b) => b.why);
  } catch (e) {
    checkFault('land-alert', 'open-bugs-reaching', e);
    return [];
  }
}

// The closing reply: the Stop payload carries it whole; the transcript may not hold it yet, and
// then its newest assistant entry is an earlier tool call with no prose (KIT-T1469).
function closingReply(p, transcriptReply) {
  const fromPayload = typeof p.last_assistant_message === 'string' ? p.last_assistant_message : '';
  return fromPayload.trim() ? fromPayload : transcriptReply || '';
}

// --- the alert ------------------------------------------------------------------

function renderAlert(root, landed, pushed, hasLanding, hasTest, openBugs = []) {
  const state = pushed
    ? 'PUSHED (building) — confirm it is LIVE once the deploy completes'
    : 'COMMITTED locally — NOT pushed yet (push at the task boundary, then confirm)';
  const lines = ['', `⚑ LANDING ALERT — work landed this turn. Tell the maintainer WHAT landed + WHAT CAN BE TESTED.`, `  State: ${state}.`, ''];
  lines.push('Receipt skeleton (the lines `t receipt` prints; complete the reply from them):');
  for (const c of landed.slice(0, MAX_LISTED)) {
    lines.push(commitLine(root, c));
    const url = pushed ? remoteCommitUrl(root, c.sha) : null;
    if (url) lines.push(`      ${url}`);
  }
  if (landed.length > MAX_LISTED) lines.push(`  …+${landed.length - MAX_LISTED} more (t receipt lists them)`);
  lines.push(FILL_LINE, '');
  lines.push('This alert is structural (KIT-T021/T099), not optional. To clear the gate:');
  if (!hasLanding) {
    const unnamed = landed.slice(0, MAX_LISTED).map((c) => c.shortSha).join(', ');
    lines.push(`  - MISSING: sha not found for ${unnamed} — name the sha (a table cell or code span counts) or say "pushed"/"deployed"/"landed";`);
  }
  if (!hasTest) {
    lines.push('  - MISSING: no UAT step or no-test tag found — state WHAT THE MAINTAINER CAN UAT — a user-facing command/experience to try (open X, run Y and read it), or "[no-test: <reason>]"; automated suites are Claude\'s to run — cite results, never assign them (KIT-D045);');
    lines.push(`    accepted: a line led by ${UAT_LEADS.map((l) => `"${l}:"`).join(', ')} with the step after it (a bold lead, a bullet list below it and ", at <sha>" before the colon all count), or "[no-test: <reason>]";`);
  }
  for (const b of openBugs) {
    const named = `OPEN BUG on this landing: ${b.id} [${b.priority || 'no priority'}] ${b.title} — its text names ${b.matched.join(', ')}, which the landed commits changed.`;
    lines.push(b.why === 'unmentioned'
      ? `  - ${named} Your reply hands nothing over, so it needs no waiver, but it must tell him in plain words that this bug is still open (use the words of its title); say that in one line (KIT-T1817);`
      : `  - ${named} Fix it, or hand the feature over only with ${waiverForm(b.id)} quoting his words (KIT-T1759); a reply that offers nothing to try, ends in [no-test: <reason>] and says the bug is open needs no waiver (KIT-T1817);`);
  }
  lines.push('  - if a deploy follows, confirm when it is LIVE (not just pushed);');
  if (!openBugs.length) lines.push('  - or "[no-alert: <reason>]" to suppress the whole gate.');
  lines.push('');
  return lines.join('\n');
}

// --- once-per-landing marker (own turn-state slot; KIT-T021) ---------------------
// Stored in the 'land' slot so housekeeping's full-overwrite of the default turn-state object
// can't clobber it (the two Stop hooks would otherwise race on one file).
const SLOT = LAND_SLOT;

function markerFor(head, pushed) {
  return `${head}:${pushed ? 'pushed' : 'local'}`;
}
function alreadyAlerted(root, head, pushed) {
  const st = readSlot(root);
  return !!st && st.alerted === markerFor(head, pushed);
}
// `listing` (the shas this alert listed, the turn start, when) is what `t receipt` reads back as its default boundary.
function recordAlerted(root, head, pushed, listing = {}) {
  writeSlot(root, { alerted: markerFor(head, pushed), ...listing });
}

// Both slot accessors fail-open (a miss → no marker → the alert simply fires, the safe direction
// for "did we tell the maintainer?").
function readSlot(root) {
  return readTurnState(root, SLOT);
}
function writeSlot(root, state) {
  writeTurnState(root, state, SLOT);
}
