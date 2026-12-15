// A sed, perl or awk call that rewrites its file operands in place.
//
//   IN_PLACE_TOOL                       sed and perl: the tools whose -i flag edits in place
//   AWK_TOOL                            awk and its variants: in place only through gawk's `inplace` library
//   editsInPlace(tool, operands, text)  true when the call's flags (and, for awk, its program text) edit in place
//
// sed and perl take -i alone, inside a cluster (`-ri`, `-pi`) or with a backup suffix glued on (`-i.bak`, `-i~`, `-i_orig`);
// the suffix is every character after the i. GNU sed also spells it --in-place[=suffix].
// gawk loads the library with `-i inplace`, `-iinplace`, `--include inplace`, `--include=inplace` or `@include "inplace"`.

export const IN_PLACE_TOOL = /^(?:sed|perl)$/i;
export const AWK_TOOL = /^(?:awk|gawk|mawk|nawk)$/i;

const IN_PLACE_FLAG = /^(?:-[A-Za-z]*i\S*|--in-place(?:=.*)?)$/;
const AWK_INCLUDE_FLAG = /^(?:-i|--include)$/;
const AWK_INCLUDE_JOINED = /^(?:-i|--include=)inplace$/;
const AWK_LIBRARY = /^['"]?inplace['"]?$/;
const AWK_INCLUDE_DIRECTIVE = /@include\s+["']?inplace\b/;

function awkEditsInPlace(operands, text) {
  if (AWK_INCLUDE_DIRECTIVE.test(text)) return true;
  return operands.some((word, i) => AWK_INCLUDE_JOINED.test(word) || (AWK_INCLUDE_FLAG.test(word) && AWK_LIBRARY.test(operands[i + 1] || '')));
}

export function editsInPlace(tool, operands, text) {
  if (IN_PLACE_TOOL.test(tool)) return operands.some((word) => IN_PLACE_FLAG.test(word));
  return AWK_TOOL.test(tool) && awkEditsInPlace(operands, text);
}
