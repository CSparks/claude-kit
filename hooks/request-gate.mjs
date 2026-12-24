#!/usr/bin/env node
// Stop — the request-capture ratchet (KIT-T005 design; the failure it fixes: an
// accepted request carried in the model's head, then buried by a pivot, never logged).
//
// Requests have no natural choke point the way `git commit` does (commit-gate.mjs),
// so we manufacture one here: every assistant turn ends at Stop. If the last user
// message looks like an actionable request and NOTHING was captured this turn, block
// the stop ONCE with a nudge. The burden flips from "remember to log" to "clear the gate".
//
// Rigid but loop-proof: `stop_hook_active` means we already nudged this stop → allow.
// Release valves: a receipt token (or a "[no-capture: reason]") in the reply, OR any
// new/changed file in the .ai capture stores this turn. Fail-open on every error.

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import {
  gitRoot,
  adopted,
  payload,
  pathExcluded,
  excludeFooter,
  loadCaptureConfig,
  ID_CITE_SRC,
  readTurnState,
  writeTurnState,
  projectAiDirs,
} from './lib.mjs';
import { frameworkStores } from '../scripts/q-framework.mjs';
import { assistantTextOf } from './lib/assistant-text.mjs';
import { fromElsewhere, harnessFrame } from './lib/harness-frames.mjs';
import { routedByCommand, routedByDispatch } from './lib/request-routing.mjs';
import { requestSignal } from './lib/request-signal.mjs';
import { checkFault } from './lib/check-fault.mjs';
import { resolve } from 'node:path';

// Built-in defaults — overridable/extendable via `capture.signals` in .ai/config.yml.
// Two families: polite/future asks AND blunt imperatives / bug reports / feel-tuning (the way
// a frustrated maintainer ACTUALLY reports — "there needs to be…", "X doesn't feel…",
// "the moon shouldn't be…", "too narrow", "no way to…", "fix the…"). Missing the blunt family
// is exactly why a real request slipped the gate. Tuned to avoid plain questions ("what does X do").
const DEFAULT_SIGNALS = [
  // polite / future asks
  "i'?d like", "can you (add|make|build|create|write|set ?up)", "could you (add|make|build|create)",
  "we should", "you should (add|make|build)", "in the future", "eventually", "down the (road|line)",
  "don'?t forget", "it would be (nice|good|great)", "let'?s\\b.*\\blater\\b", "remember to",
  "at some point", "would be (nice|good|worth)",
  // blunt imperatives / bug reports / feel-tuning
  "there (needs?|should|has|have|is|are|'?s)\\b", "needs? to (be|have|feel|look|work|render|exist)",
  "should(n'?t)? (be|have|feel|look|render|work|exist)", "do(es)? ?(n'?t| not) (feel|look|work|render|line up|match|exist)",
  "is ?n'?t (working|right|correct|enough)", "too (slow|fast|narrow|wide|small|big|dark|bright|short|tall|low|high|thin|sparse)\\b",
  "\\b(is|are) (too|way too|not)\\b", "\\b(is|are|seems?|looks?) broken\\b", "no (easy )?way to\\b",
  "needs? (a )?(fix|fixing|wider|widening|work)\\b", "fix (this|the|that|it|these|those)\\b",
  "make (it|them|the|this|these) ", "add (a|an|the|some|more) ", "feels? (like|too|wrong|off)\\b",
  "should feel", "near .{0,16} enough\\b", "not .{0,16} enough\\b",
];

// A reply satisfies the gate if it carries a routing receipt or an explicit dismissal.
// The id atom is the shared ID_CITE_SRC (KIT-T059 — this regex previously accepted any
// [A-Z] type letter while commit-gate required [TDNQ]).
const RECEIPT = new RegExp(
  String.raw`\[no-?capture\b|(?:→|->)\s*[^\n]*\b(logged|filed|captured|routed|recorded|opened|amended)\b|\b${ID_CITE_SRC}\b[^\n]*\b(logged|filed|captured|recorded|amended|created|opened)\b`,
  'i',
);

// The file-valve counts the stores a request is written to as a fresh file: the inbox (`cap`),
// decisions (`t decide`), requests (`t request`) and questions (`t question`). It deliberately
// does NOT count tickets, which active work edits EVERY turn: that would hold the valve
// permanently open and let a brand-new request slip. A ticket capture releases via the receipt
// token in the reply (RECEIPT).
const CAPTURE_STORES = ['inbox', 'decisions', 'requests', 'questions'];
const NON_CAPTURE = /^(README|_TEMPLATE|INDEX|REGRESSIONS)\b/i;

const ROUTED_SLOT = 'request-gate-routed'; // the prompts a Stop already found routed
const ROUTED_KEYS_MAX = 50;

main().catch((e) => {
  checkFault('request-gate', 'request-capture', e);
  process.exit(0);
});

async function main() {
  const p = await payload();
  if (p.stop_hook_active) process.exit(0);              // already nudged this stop — never loop
  const root = gitRoot();
  if (!adopted(root)) process.exit(0);

  const cfg = loadCaptureConfig(root, DEFAULT_SIGNALS);
  if (cfg.enabled === false) process.exit(0);
  // KIT-T051: a repo-wide exclusion (a glob covering the .ai store under `request-capture`
  // or '*') disables this process gate, mirroring `capture.enabled: false`.
  if (pathExcluded(root, 'request-capture', '.ai/inbox')) process.exit(0);

  const tx = p.transcript_path;
  const parsed = tx && existsSync(tx) ? parseTranscript(tx) : {};
  const snapshot = readTurnState(root, 'request-capture') || {};
  const snapshotPrompt = typeof snapshot.prompt === 'string' && !isSystemNotice(snapshot.prompt) && !COMPACT_PREAMBLE.test(snapshot.prompt)
    ? snapshot.prompt : '';
  const lastUser = parsed.lastUser || snapshotPrompt;
  const lastAssistant = [parsed.sinceUser, p.last_assistant_message].filter(Boolean).join('\n');
  const turnStartMs = parsed.turnStartMs || Number(snapshot.ts) || 0;
  if (!lastUser) process.exit(0);

  if (!requestSignal(cfg.signals, lastUser)) process.exit(0); // not request-shaped

  const promptKey = `${turnStartMs}:${lastUser.slice(0, 200)}`;
  const answered = (readTurnState(root, ROUTED_SLOT) || {}).keys || [];
  if (answered.includes(promptKey)) process.exit(0);               // routed in an earlier Stop: never ask twice
  const routed = RECEIPT.test(lastAssistant)                       // routed/dismissed in any reply since the prompt
    || routedByCommand(parsed.commands || [])                      // cap, or a t verb that records an item or comment
    || routedByDispatch(parsed.prompts || [], lastUser)            // a dispatch carrying the maintainer's words
    || (turnStartMs && capturedSince(root, turnStartMs))           // captured to a store
    || (turnStartMs && routedElsewhere(root, turnStartMs, parsed.commands || [])); // the kit, a framework or a store named in the turn
  if (routed) {
    writeTurnState(root, { keys: [...answered, promptKey].slice(-ROUTED_KEYS_MAX) }, ROUTED_SLOT);
    process.exit(0);
  }
  if ((readTurnState(root, 'request-gate-fired') || {}).key === promptKey) process.exit(0); // already nudged for this prompt

  writeTurnState(root, { key: promptKey }, 'request-gate-fired');
  const quote = lastUser.replace(/\s+/g, ' ').trim().slice(0, 120);
  process.stderr.write(
    `⚠ Possible un-captured request: "${quote}"\n` +
    `Route it (cap / a ticket / a decision) or add "[no-capture: reason]" to your reply, then stop.\n` +
    excludeFooter('request-capture')
  );
  process.exit(cfg.mode === 'warn' ? 0 : 2);            // block-once (rigid) unless mode: warn
}

// --- transcript ---------------------------------------------------------------

function parseTranscript(file) {
  let lines;
  try {
    lines = readFileSync(file, 'utf8').split('\n').filter(Boolean);
  } catch {
    return {};
  }
  let lastUser = null, lastAssistant = null, turnStartMs = 0, userResolved = false;
  const sinceUser = [];
  const commands = [];
  const prompts = [];
  for (let i = lines.length - 1; i >= 0; i--) {
    let e;
    try { e = JSON.parse(lines[i]); } catch { continue; }
    const role = e?.type || e?.message?.role;
    const content = e?.message?.content;
    if (role === 'assistant' && !userResolved) {
      const text = assistantTextOf(content);
      lastAssistant ||= text;
      sinceUser.push(text);
      if (Array.isArray(content)) {
        for (const b of content) {
          if (!b || b.type !== 'tool_use') continue;
          if (typeof b.input?.command === 'string') commands.push(b.input.command);
          if (/^(?:agent|task)$/i.test(b.name || '') && typeof b.input?.prompt === 'string') prompts.push(b.input.prompt);
        }
      }
      continue;
    }
    if (!userResolved && role === 'user' && !isToolResult(content) && e?.isMeta !== true && !fromElsewhere(e)) {
      const text = extractText(content);
      if (text && text.trim() && !isSystemNotice(text)) {
        // The first real user-role message walking back IS this turn's input. If that's the
        // harness compaction summary (KIT-T088), there is NO genuine request this turn — resolve
        // the slot to nothing and STOP, rather than walking back to a pre-compaction request that
        // was already handled in its own turn (resurrecting it is the false positive being killed).
        userResolved = true;
        if (!isCompactionSummary(e, text)) {
          lastUser = text;
          turnStartMs = Date.parse(e?.timestamp || '') || 0;
        }
      }
    }
    if (userResolved && lastAssistant) break;
  }
  return { lastUser, lastAssistant, turnStartMs, sinceUser: sinceUser.join('\n'), commands, prompts };
}

function extractText(content) {
  if (typeof content === 'string') return content;
  if (Array.isArray(content)) {
    return content.filter((b) => b && b.type === 'text' && typeof b.text === 'string')
      .map((b) => b.text).join('\n');
  }
  return '';
}

function isToolResult(content) {
  return Array.isArray(content) && content.some((b) => b && b.type === 'tool_result');
}

// Harness-injected user-role notices (background-task completions, system notifications,
// reminders, the gate's own echoed feedback) are NOT maintainer requests. The PRIMARY guard
// is the transcript's own `isMeta: true` flag (set on slash-command/skill expansions, the
// local-command caveat, and stop-hook feedback — every injected user-role entry). This text
// match is a fail-safe for the rare entry that lacks the flag. The bug it closes: a `cap`/
// `standup` skill prompt ("Classify and route the following…") is request-shaped, so when it
// was treated as the last user message it tripped the gate on the skill's OWN instructions.
// A subagent hand-back (`<agent-message from="…">`, the `[Subagent hand-back]` frame) and a peer session's message
// (`<cross-session-message from="…">`) are injected by the harness whatever the way they arrive, so they never are a
// request; lib/harness-frames.mjs holds the one list of those frames.
function isSystemNotice(text) {
  return harnessFrame(text);
}

// A context-COMPACTION summary is injected as a user-role entry ("This session is being continued
// from a previous conversation…"), but it is harness-generated, not a maintainer request — and
// anything actionable in it is already on disk (tickets/SESSION.md) per the flush discipline, so
// flagging it as un-captured is a pure false positive (KIT-T088). The transcript's own
// `isCompactSummary` flag marks it precisely; the preamble match is a fail-safe for a synthetic
// entry that ever lacks the flag.
const COMPACT_PREAMBLE = /^\s*This session is being continued from a previous conversation that ran out of context\b/;
function isCompactionSummary(entry, text) {
  return entry?.isCompactSummary === true || COMPACT_PREAMBLE.test(text);
}

// --- "did this turn capture anything?" ----------------------------------------

function capturedSince(root, ms) {
  const tol = ms - 1500; // small clock skew tolerance
  for (const store of CAPTURE_STORES) {
    const dir = join(root, '.ai', store);
    let names;
    try { names = readdirSync(dir); } catch { continue; }
    for (const n of names) {
      if (!n.endsWith('.md') || NON_CAPTURE.test(n)) continue;
      try {
        if (statSync(join(dir, n)).mtimeMs >= tol) return true;
      } catch { /* ignore */ }
    }
  }
  return false;
}

// Config parsing lives in lib.loadCaptureConfig (KIT-T059) — one home for every
// tolerant YAML-subset scanner.


// A request routed out of the session repo counts as captured when it landed in a store the
// session is entitled to touch: an adopted framework's (the repo's submodules), the kit's (kit
// bugs and features are everyone's business), or a project the turn NAMED (`--project <name>`).
// Arbitrary registered projects do not count. Those stores are not edited every turn by routine
// work, so ANY new or changed item in one releases the valve.
const ROUTED_STORES = ['inbox', 'tickets', 'decisions', 'questions', 'notes'];
const KIT_PROJECT = 'claude-kit';

function scopedStoreDirs(root, commands) {
  const own = resolve(root, '.ai').toLowerCase();
  const dirs = frameworkStores(root).map((f) => f.aiDir);
  const named = new Set([KIT_PROJECT]);
  for (const c of commands) for (const m of c.matchAll(/--project[ =]["']?([\w-]+)/g)) named.add(m[1].toLowerCase());
  if (process.env.CLAUDE_KIT_BUG_STORE) dirs.push(join(process.env.CLAUDE_KIT_BUG_STORE, '.ai'));
  try {
    for (const p of projectAiDirs()) if (named.has(String(p.name).toLowerCase())) dirs.push(p.aiDir);
  } catch { /* no registry */ }
  return [...new Set(dirs.map((d) => resolve(d)))].filter((d) => d.toLowerCase() !== own);
}

function routedElsewhere(root, ms, commands) {
  const tol = ms - 1500;
  try {
    for (const dir of scopedStoreDirs(root, commands)) {
      for (const store of ROUTED_STORES) {
        let names;
        try { names = readdirSync(join(dir, store)); } catch { continue; }
        for (const n of names) {
          if (!n.endsWith('.md') || NON_CAPTURE.test(n)) continue;
          try { if (statSync(join(dir, store, n)).mtimeMs >= tol) return true; } catch { /* ignore */ }
        }
      }
    }
  } catch (e) {
    checkFault('request-gate', 'routed-store', e);
  }
  return false;
}
