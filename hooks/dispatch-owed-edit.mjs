// dispatch-owed-edit.mjs — a brief that leaves a file to another session and asks for text meant for that file is told to
// open a ticket for the owed edit and check that the owner is alive (KIT-T2192). A warning, never a block.
//
//   owedEditWarning(prompt) -> '' | one NOTE line
//   OWED_EDIT_CHECK         -> the check id, for the ignore file

export const OWED_EDIT_CHECK = 'dispatch-owed-edit';
const ANOTHER = String.raw`(?:another|other|a different|the peer|peer) session`;
const LEFT_TO_ANOTHER = new RegExp(String.raw`\b(?:reserv\w+|belongs?|owned)\b[^.\n]{0,80}\b${ANOTHER}\b|\b${ANOTHER}(?:'s\b|\s+(?:owns|holds|reserves|has)\b)`, 'i');
const TEXT_FOR_IT = /\b(?:draft|propose|prepare|write|put|list)\b[^.\n]{0,80}\b(?:rows?|entr(?:y|ies)|wording|(?:lines?|text|paragraph|section)\s+(?:for|to\s+(?:add|go|carry)))\b/i;

export function owedEditWarning(prompt) {
  const brief = String(prompt || '');
  if (!LEFT_TO_ANOTHER.test(brief) || !TEXT_FOR_IT.test(brief)) return '';
  return 'NOTE: this brief leaves a file to another session and asks for text meant for it (KIT-T2192). File the owed edit as an open ticket now, check with ListAgents that the owning session is alive, and ask Chris who makes the edit if it is not.';
}
