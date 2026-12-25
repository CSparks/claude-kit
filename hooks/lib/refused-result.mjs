// refused-result — whether a tool result in a transcript says that a hook refused the call. Every reader asks here.
//
//   resultText(block)      -> the text of a tool_result block
//   isRefusal(row, block)  -> true when `block`, a tool result of `row`, is a hook's refusal
//   namesBlock(text)       -> true when the text holds the word a kit refusal opens with
//
// A command hook's refusal reads `PreToolUse:<tool> hook error`. One from the hooks module stands in <tool_use_error>, as do
// Claude Code's own errors: the row tells them apart by the kind of denial. A row a compaction copied names no kind, so there
// the first line has to hold the kit's word.

const COMMAND_HOOK = /^\s*PreToolUse:\S+ hook error/;
const OWN_ERROR = '<tool_use_error>';
const DENIED = 'permission-rule';
const BLOCK_WORD = /\bBLOCK(?:ED| TRIAGE)\b/;

export const namesBlock = (text) => BLOCK_WORD.test(text);

export function resultText(block) {
  if (typeof block?.content === 'string') return block.content;
  return Array.isArray(block?.content) ? block.content.map((part) => part?.text).filter((text) => typeof text === 'string').join('\n') : '';
}

const denial = (row, block) => row.toolDenialKind ?? row.tool_result_meta?.find((call) => call?.id === block.tool_use_id)?.non_execution_kind;

export function isRefusal(row, block) {
  const text = resultText(block);
  if (COMMAND_HOOK.test(text)) return true;
  if (!text.startsWith(OWN_ERROR)) return false;
  const copied = row.toolUseResult === undefined && row.tool_result_meta === undefined;
  return denial(row, block) === DENIED || (copied && namesBlock(text.slice(OWN_ERROR.length).trim().split('\n')[0]));
}
