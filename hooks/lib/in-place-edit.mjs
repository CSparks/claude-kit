// A sed, perl or awk call that rewrites its file operands in place.
//
//   IN_PLACE_TOOL                       sed and perl: the tools whose -i flag edits in place
//   AWK_TOOL                            awk and its variants: in place only through gawk's `inplace` library
//   editsInPlace(tool, operands, text)  true when the call's flags (and, for awk, its program text) edit in place;
//                                       `operands` holds each word as written and as the shell resolves it
//   awkInPlaceText(text)                true when text holds an awk word followed by the word `inplace` (the ambiguous-quoting scan)
//
// sed and perl take -i alone, inside a cluster (`-ri`, `-pi`, `-0777pi`) or with a backup suffix glued on (`-i.bak`, `-i~`):
// the suffix is every character after the i. A cluster letter that takes the rest of the word as its value (perl -M, -I, -e;
// sed -e, -f) ends the cluster, so `perl -Mwarnings` is no in-place edit. GNU sed spells it --in-place[=suffix], and
// getopt accepts any abbreviation down to --i.
// awk: any operand or program text with the word `inplace` counts, the library's name in every spelling gawk loads it by
// (`-i inplace`, `--include=lib/inplace.awk`, `@include "inplace"`).

export const IN_PLACE_TOOL = /^(?:sed|perl)$/i;
export const AWK_TOOL = /^(?:awk|gawk|mawk|nawk)$/i;

const LONG_IN_PLACE = /^--i(?:n(?:-(?:p(?:l(?:a(?:ce?)?)?)?)?)?)?(?:=.*)?$/;
const CLUSTER = /^-[A-Za-z0-9]+\S*$/;
const PERL_TAKES_REST = /^[MmIeEFx]$/;
const SED_TAKES_REST = /^[ef]$/;
const INPLACE = String.raw`(?:(?<![A-Za-z0-9_])|(?<=-[A-Za-z]*))i?inplace\b`;
const AWK_INPLACE_WORD = new RegExp(INPLACE, 'i');
const AWK_WORD_THEN_INPLACE = new RegExp(String.raw`\b(?:awk|gawk|mawk|nawk)\b[^;|&\n]*${INPLACE}`, 'i');

function clusterEditsInPlace(flag, takesRest) {
  if (!CLUSTER.test(flag)) return false;
  for (const letter of flag.slice(1)) {
    if (letter === 'i') return true;
    if (takesRest.test(letter)) return false;
  }
  return false;
}

export const awkInPlaceText = (text) => AWK_WORD_THEN_INPLACE.test(text);

export function editsInPlace(tool, operands, text) {
  if (AWK_TOOL.test(tool)) return AWK_INPLACE_WORD.test(text) || operands.some((word) => AWK_INPLACE_WORD.test(word));
  if (!IN_PLACE_TOOL.test(tool)) return false;
  const takesRest = /^perl$/i.test(tool) ? PERL_TAKES_REST : SED_TAKES_REST;
  return operands.some((word) => LONG_IN_PLACE.test(word) || clusterEditsInPlace(word, takesRest));
}
