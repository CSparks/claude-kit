// blocks-hit — a subagent's report names every kit hook block its run hit (KIT-T1884). A read-only agent may not run `cap`,
// so it cannot ticket its own block; its report carries a `Blocks hit:` line and the coordinator tickets from it. The
// SubagentStop check (blocks-hit-check.mjs) holds an agent whose transcript shows a block and whose report lacks the line.
//
//   BLOCKS_HIT_RULE                -> the report rule, as the subagent guide prints it
//   kitBlocks(transcriptFile)      -> [{ check, line }] each kit hook refusal in the agent's transcript, oldest first
//   agentReport(transcriptFile)    -> the report: the last SubagentHandback message, else the last assistant text
//   agentReports(transcriptFile)   -> [report] every hand-back message and the last text, oldest first
//   namesBlocks(report)            -> true when the report carries a `Blocks hit:` line
//   waitingTurn(transcriptFile)    -> true when the stop ends a turn that only waits: the harness delivers reports through
//                                     SubagentHandback (its instruction stands in the transcript), the agent has not called it
//                                     yet, and a background shell it started has no finish notice. The harness wakes the agent
//                                     when the shell ends, so that turn's text is no report (KIT-T2014).
//   checkIdOf(text, fallback?)     -> the check id a hook refusal names
//   strictChecks(report, checks)   -> the checks the report's `Blocks hit:` text calls a too-strict gate

import { readFileSync } from 'node:fs';
import { shellCommands } from '../orphan-shells.mjs';

export const BLOCKS_HIT_RULE = 'Your report ends with a `Blocks hit:` line naming each kit hook block this run hit: its check id, its kind (process failure, kit bug, known kit bug, gate too strict: the block stopped reasonable work) and what you did instead; `Blocks hit: none` when there were none. A read-only agent never runs cap: the coordinator tickets what that line names.';

const HANDBACK_TOOL = 'SubagentHandback';
const HOOK_REFUSAL = /\bhook error\b/;
const BLOCK_WORD = /\bBLOCK(?:ED| TRIAGE)\b/;
const CHECK_ID = /\(id: ([\w-]+)\)|check-id:? ([\w-]+)/;
const BLOCKS_LINE = /^[\s>*_\-•]*(?:\d+[.)]\s*)?[*_]*Blocks hit[*_]*\s*:/im;
const LINE_SHOWN_CHARS = 160;

function rows(file) {
  try {
    return readFileSync(file, 'utf8').split('\n').filter(Boolean).flatMap((line) => {
      try { return [JSON.parse(line)]; } catch { return []; }
    });
  } catch {
    return [];
  }
}

const contentOf = (row) => (Array.isArray(row?.message?.content) ? row.message.content : []);
const resultText = (block) => (typeof block.content === 'string' ? block.content : Array.isArray(block.content) ? block.content.map((c) => c?.text || '').join('\n') : '');

export function kitBlocks(file) {
  return rows(file).flatMap(contentOf).filter((b) => b?.type === 'tool_result').map(resultText)
    .filter((text) => HOOK_REFUSAL.test(text) && BLOCK_WORD.test(text))
    .map((text) => {
      const line = text.split('\n').find((l) => /\bBLOCKED\b/.test(l)) || text.split('\n')[0];
      return { check: checkIdOf(text), line: line.trim().slice(0, LINE_SHOWN_CHARS) };
    });
}

export function agentReport(file) {
  let report = '';
  for (const block of rows(file).filter((r) => r.type === 'assistant').flatMap(contentOf)) {
    if (block?.type === 'tool_use' && block.name === HANDBACK_TOOL) report = String(block.input?.message || '');
    else if (block?.type === 'text' && block.text?.trim()) report = block.text;
  }
  return report;
}

/**
 * Every report the agent gave: each SubagentHandback message (a second one may have been refused as a duplicate, and its
 * text is still the agent's report) and the last plain text, oldest first.
 */
export function agentReports(file) {
  const reports = [];
  let lastText = '';
  for (const block of rows(file).filter((r) => r.type === 'assistant').flatMap(contentOf)) {
    if (block?.type === 'tool_use' && block.name === HANDBACK_TOOL) reports.push(String(block.input?.message || ''));
    else if (block?.type === 'text' && block.text?.trim()) lastText = block.text;
  }
  return lastText ? [...reports, lastText] : reports;
}

const userText = (row) => (typeof row?.message?.content === 'string' ? row.message.content : contentOf(row).map((b) => (typeof b?.text === 'string' ? b.text : '')).join('\n'));
const FINISH_NOTICE = '<task-notification>';

export function waitingTurn(file) {
  const all = rows(file);
  if (!all.some((r) => r.type === 'user' && userText(r).includes(HANDBACK_TOOL))) return false;
  if (all.filter((r) => r.type === 'assistant').flatMap(contentOf).some((b) => b?.type === 'tool_use' && b.name === HANDBACK_TOOL)) return false;
  const notices = all.filter((r) => r.type === 'user').map(userText).filter((t) => t.includes(FINISH_NOTICE)).join('\n');
  return [...shellCommands(file).keys()].some((id) => !notices.includes(`<task-id>${id}</task-id>`));
}

export const namesBlocks =(report) => BLOCKS_LINE.test(String(report || ''));

/** The check id a hook refusal text names, or `fallback` when it names none. */
export function checkIdOf(text, fallback = 'unnamed') {
  const m = CHECK_ID.exec(String(text || ''));
  return m ? m[1] || m[2] : fallback;
}

/** Of `checks`, those the report's `Blocks hit:` text calls a too-strict gate (an item mentions the id and "too strict"). */
export function strictChecks(report, checks) {
  const text = String(report || '');
  const at = text.search(BLOCKS_LINE);
  if (at < 0) return [];
  const items = text.slice(at).split(/[;\n]/).filter((item) => /too strict/i.test(item));
  return [...new Set(checks)].filter((check) => items.some((item) => item.includes(check)));
}
