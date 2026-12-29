#!/usr/bin/env node
// sync-rule-block-agents.mjs — rewrites the replacement table and the standing-rules block of each agents/*.md from their sources
// (replacementTableText in hooks/lib/agent-gate-guide.mjs, standingRulesText in hooks/lib/rule-block.mjs). Idempotent: a file that
// already carries both is left byte for byte as it is. Nothing outside the table-and-block span changes.
//   node scripts/sync-rule-block-agents.mjs [--check]    --check lists the stale files and exits 1 when any exist, writing nothing
//   syncAgents(dir, { write }) -> [file name of each agent definition that was (or, with write false, would be) rewritten]

import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { REPLACEMENT_TITLE, replacementTableText } from '../hooks/lib/agent-gate-guide.mjs';
import { RULE_BLOCK_TITLE, standingRulesText } from '../hooks/lib/rule-block.mjs';

// The title up to its note in brackets, so a definition is found when that note's words differ.
export const BLOCK_HEAD = RULE_BLOCK_TITLE.slice(0, RULE_BLOCK_TITLE.indexOf('(') + 1);
// The table's title likewise: up to its question mark.
const TABLE_HEAD = REPLACEMENT_TITLE.slice(0, REPLACEMENT_TITLE.indexOf('?') + 1);
const BLANK_LINE = '\n\n';
const AGENTS_DIR = fileURLToPath(new URL('../agents/', import.meta.url));

/** The definition text with its table-and-block span replaced, or null when the text has no standing-rules block to anchor on. */
export function syncedText(text) {
  const blockStart = text.indexOf(BLOCK_HEAD);
  if (blockStart < 0) return null;
  const blockEnd = text.indexOf(BLANK_LINE, blockStart);
  const titleAt = text.indexOf(TABLE_HEAD);
  const start = titleAt >= 0 && titleAt < blockStart ? titleAt : blockStart;
  const end = blockEnd < 0 ? text.length : blockEnd;
  return `${text.slice(0, start)}${replacementTableText()}${BLANK_LINE}${standingRulesText()}${text.slice(end)}`;
}

export function syncAgents(dir = AGENTS_DIR, { write = true } = {}) {
  const files = readdirSync(dir).filter((name) => name.endsWith('.md') && name !== 'README.md');
  return files.filter((name) => {
    const path = join(dir, name);
    const text = readFileSync(path, 'utf8');
    const next = syncedText(text);
    if (next === null || next === text) return false;
    if (write) writeFileSync(path, next);
    return true;
  });
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const check = process.argv.includes('--check');
  const changed = syncAgents(AGENTS_DIR, { write: !check });
  console.log(`${check ? 'stale' : 'rewritten'}: ${changed.length} agent definition(s)${changed.length ? ` (${changed.join(', ')})` : ''}`);
  process.exit(check && changed.length ? 1 : 0);
}
