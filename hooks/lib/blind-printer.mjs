// blind-printer.mjs — a piece of a command whose quoting cannot be trusted that only PRINTS its words (KIT-T2033).
//
//   printsOnly(piece) -> boolean
//     piece: one piece of blindSegments(), cut on every operator and again on every substitution start, so no operator or
//     substitution of the real command hides inside it. True when the piece's command word is `echo` or `printf`: every
//     other word, a `git stash` inside a label included, is text the program prints and never a command. Leading `if`, `do`,
//     `then`, `{`, env assignments, a case header (`case $x in`) and a case label (`stash*)`) are skipped; any other word before the printer, or a quote
//     that leaves the command word unclear, keeps the piece judged as a command.

import { commandName } from './command-lead.mjs';

const WORD_SEPARATOR = /[\s"'`]+/;
const PRINTER = /^(?:echo|printf)$/i;
const BEFORE_COMMAND = /^(?:!|if|then|else|elif|do|while|until|\{|[^()\s=]*\)|[A-Za-z_][A-Za-z0-9_]*=.*)$/;

const CASE_HEADER = /^\s*case\s+\S+\s+in\s+/;

export function printsOnly(piece) {
  const words = String(piece).replace(CASE_HEADER, '').split(WORD_SEPARATOR).map((w) => w.replace(/^\(+/, '')).filter(Boolean);
  const lead = words.find((w) => !BEFORE_COMMAND.test(w));
  return lead !== undefined && PRINTER.test(commandName(lead));
}
