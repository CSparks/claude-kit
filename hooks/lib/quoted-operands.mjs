// quoted-operands.mjs — the operands of a writing command as the shell reads them (KIT-T1906): a quoted path that holds a space
// is one operand (`Set-Content "C:\Users\Chris Sparks\x.py"`), not the fragments a blind split leaves.
//
//   pathOperands(argText, blindOperands, shell) -> string[]   the operand paths of the text after a tool word
//     `blindOperands` (the whitespace and quote split) answers when no shell is named or the quoting is ambiguous, and its
//     pieces join the answer for an operand that holds a substitution, whose inner words a shell may run as paths.

import { lex, words } from './shell-lexer.mjs';

const SUBSTITUTION = /\$\(|`/;

export function pathOperands(argText, blindOperands, shell) {
  if (!shell) return blindOperands;
  const { tokens, ambiguity } = lex(argText, { shell });
  if (ambiguity) return blindOperands;
  return tokens.filter((t) => t.kind === 'word')
    .flatMap((word) => (SUBSTITUTION.test(word.raw) ? [word.literal, ...words(word.raw, { blind: true }).map((w) => w.raw)] : [word.literal]));
}
