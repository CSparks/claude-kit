// The `t` verbs that file or write a non-ticket store item (KIT-T509): note, epic, request,
// question, notes, session, uat (a UAT handoff, KIT-D184). t.mjs routes here; each verb validates its args, writes through its
// own module, and refreshes the derived board + cache like every other mutation.
//
//   runVerb(cmd, rest, flags, root, refresh) -> true when `cmd` was one of these verbs

import { readFileSync } from 'node:fs';
import { relative } from 'node:path';
import { createItem, KINDS } from './t-create.mjs';
import { appendNotes } from './t-notes.mjs';
import { editSection } from './t-edit.mjs';
import { editSession, writeSession } from './t-session.mjs';
import { runConfig } from './config-edit.mjs';
import { RED_USAGE, runRedByDesign } from './t/red-by-design.mjs';
import { RECORD_USAGE, UAT_LOG, recordHandoff } from '../hooks/lib/uat-day.mjs';
import { SIGN_USAGE, signTickets } from './t-sign.mjs';

const USAGE = {
  sign: SIGN_USAGE,
  'red-by-design': RED_USAGE,
  uat: RECORD_USAGE,
  note: 't note "<title>" [--body "<text>" | --file <path>] [--links A,B]',
  epic: 't epic "<title>" [--body "<text>" | --file <path>] [--priority <p>] [--links A,B]',
  request: 't request "<title>" [--body "<text>" | --file <path>] [--priority <p>] [--links A,B]',
  question: 't question "<question>" [--body "<detail>" | --file <path>] [--answerable-by chris|claude]',
  notes: 't notes <id> "<prose>" | --file <path>',
  edit: 't edit <id> --section Description|Plan|Notes|Body --file <path>',
  config: 't config get <dotted.key> | t config set <dotted.key> <value>… (several values make a list; e.g. broker.affected.conformance "cargo t -p game --test conformance")',
  session: 't session "<text>" | --file <path> [--append] | --replace --file <path> | --fix "<old>" "<new>" [--all] | --drop "<text>"',
};

export const VERBS = Object.keys(USAGE);

const fileOr = (flags, fallback) => (flags.file ? readFileSync(flags.file, 'utf8') : fallback);

function fail(cmd) {
  console.error(`usage: ${USAGE[cmd]}`);
  process.exit(2);
}

export async function runVerb(cmd, rest, flags, root, refresh) {
  if (!VERBS.includes(cmd)) return false;
  if (cmd === 'session') {
    if (flags.fix || flags.drop) {
      const r = editSession(root, { fix: flags.fix, drop: flags.drop, all: flags.all });
      await refresh(root);
      const what = flags.fix ? 'fixed' : `dropped ${r.changed} ${r.changed === 1 ? 'entry' : 'entries'}`;
      process.stdout.write(`session: ${relative(root, r.path)} ${what}${r.backup ? `; previous kept at ${relative(root, r.backup)}` : ''}\n`);
      return true;
    }
    if (flags.replace && !flags.file) fail(cmd);
    const r = writeSession(root, fileOr(flags, rest.join(' ')), { append: flags.append, replace: flags.replace, fromFile: !!flags.file });
    await refresh(root);
    const how = flags.replace ? 'replaced' : flags.append ? 'appended' : 'noted';
    process.stdout.write(`session: ${relative(root, r.path)} ${how} (${r.lines} lines)${r.backup ? `; previous kept at ${relative(root, r.backup)}` : ''}\n`);
    return true;
  }
  if (cmd === 'sign') {
    const [decision, ...tickets] = rest;
    if (!decision || !tickets.length) fail(cmd);
    try {
      const r = signTickets(root, decision, tickets.join(' '));
      await refresh(root);
      process.stdout.write(`sign: ${r.id} signed ${r.tickets.join(', ')}\n`);
    } catch (e) {
      console.error(e.message);
      process.exit(1);
    }
    return true;
  }
  if (cmd === 'uat') {
    if (!flags.run || !flags.do) fail(cmd);
    try {
      const r = recordHandoff(root, { run: flags.run, doWhat: flags.do });
      process.stdout.write(`uat: handoff recorded ${r.at} -> ${UAT_LOG}\n`);
    } catch (e) {
      console.error(e.message);
      process.exit(1);
    }
    return true;
  }
  if (cmd === 'red-by-design') {
    try {
      process.stdout.write(`${runRedByDesign(root, rest, flags)}\n`);
    } catch (e) {
      if (e.message === 'usage') fail(cmd);
      console.error(e.message);
      process.exit(1);
    }
    return true;
  }
  if (cmd === 'config') {
    try {
      process.stdout.write(`config: ${runConfig(root, rest)}\n`);
    } catch (e) {
      if (e.message === 'usage') fail(cmd);
      console.error(e.message);
      process.exit(1);
    }
    return true;
  }
  if (cmd === 'edit') {
    const [id] = rest;
    if (!id || !flags.section || !flags.file) fail(cmd);
    const r = editSection(root, id, flags.section, readFileSync(flags.file, 'utf8'));
    await refresh(root);
    process.stdout.write(`edit: ${r.id} ${r.section} replaced in ${relative(root, r.path)}
`);
    return true;
  }
  if (cmd === 'notes') {
    const [id, ...words] = rest;
    if (!id) fail(cmd);
    const r = appendNotes(root, id, fileOr(flags, words.join(' ')));
    await refresh(root);
    process.stdout.write(`notes: ${r.id} + ${relative(root, r.path)}\n`);
    return true;
  }
  const title = rest.join(' ');
  if (!title.trim()) fail(cmd);
  const r = createItem(root, cmd, title, { ...flags, body: fileOr(flags, flags.body) });
  await refresh(root);
  process.stdout.write(`${cmd}: ${r.id} -> ${relative(root, r.path)}\n`);
  return true;
}

export { KINDS };
