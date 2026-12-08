#!/usr/bin/env node
// asked — the questions the maintainer asks and their answers, outside any session (KIT-T1821).
//
//   asked answer <id> <text...>           attach an answer in plain words (a later answer is added, never overwritten)
//   asked dismiss <id> [reason...]        the recorded sentence was not a question
//   asked list [--all]                    open questions, newest first; --all adds answered and dismissed
//   asked add --project P --words W [--message M] [--at ISO] [--answer A] [--answered-at ISO]   record one by hand (backfill)
//   asked seen                            every answer so far counts as seen
//   asked notify on|off|status            a desktop notification when an answer is recorded (off by default)
//   asked page                            rewrite the local page and print its path
//
// The store is `<claude home>/claude-kit-asked/`; hooks/lib/asked-store.mjs holds the format.

import { fileURLToPath } from 'node:url';
import { askedDir, addQuestion, answerQuestion, dismissQuestion, markSeen, readConfig, readState, recordStatus, writeConfig } from '../hooks/lib/asked-store.mjs';
import { notifyAnswered } from '../hooks/lib/asked-notify.mjs';
import { writePage } from '../hooks/lib/asked-page.mjs';

const SESSION = process.env.CLAUDE_SESSION_ID || process.env.CLAUDE_CODE_SESSION_ID || 'cli';
const SHOWN_CHARS = 160;

function option(args, name) {
  const at = args.indexOf(`--${name}`);
  return at === -1 ? undefined : args[at + 1];
}

const line = (r) => `${r.id}  ${recordStatus(r).padEnd(9)} ${r.project}  ${r.asked.slice(0, 16).replace('T', ' ')}  ${r.words.slice(0, SHOWN_CHARS)}`;

export function run(args, dir = askedDir(), notifier) {
  const [verb, ...rest] = args;
  if (verb === 'answer') {
    const record = answerQuestion(dir, rest[0], { text: rest.slice(1).join(' '), session: SESSION });
    writePage(dir);
    notifyAnswered(dir, record, notifier);
    return `answered ${record.id} (${record.answers.length} answer${record.answers.length === 1 ? '' : 's'} on record)`;
  }
  if (verb === 'dismiss') {
    const record = dismissQuestion(dir, rest[0], { reason: rest.slice(1).join(' '), session: SESSION });
    writePage(dir);
    return `dismissed ${record.id}`;
  }
  if (verb === 'list') {
    const records = readState(dir).records.filter((r) => rest.includes('--all') || recordStatus(r) === 'open');
    return records.length ? records.map(line).join('\n') : 'no open questions';
  }
  if (verb === 'add') {
    const words = option(rest, 'words');
    if (!words) throw new Error('asked add needs --words "<the question as written>"');
    const record = addQuestion(dir, { project: option(rest, 'project') || 'unknown', session: 'backfill', words, message: option(rest, 'message') || words, at: option(rest, 'at'), source: 'backfill' });
    if (!record) return 'already recorded';
    const answer = option(rest, 'answer');
    if (answer) answerQuestion(dir, record.id, { text: answer, session: 'backfill', at: option(rest, 'answered-at') });
    writePage(dir);
    return `recorded ${record.id}`;
  }
  if (verb === 'seen') { markSeen(dir); writePage(dir); return 'all answers so far are marked seen'; }
  if (verb === 'notify') {
    if (rest[0] === 'on' || rest[0] === 'off') writeConfig(dir, { notify: rest[0] === 'on' });
    return `desktop notification: ${readConfig(dir).notify ? 'on' : 'off'}`;
  }
  if (verb === 'page') return writePage(dir);
  throw new Error('usage: asked answer <id> <text> | dismiss <id> [why] | list [--all] | add --words W ... | seen | notify on|off | page');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    console.log(run(process.argv.slice(2)));
  } catch (error) {
    console.error(`asked: ${error.message}`);
    process.exit(1);
  }
}
