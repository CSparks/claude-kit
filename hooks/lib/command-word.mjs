// command-word.mjs — where a segment's command word starts (KIT-T1962, KIT-T1965).
//   fromCommandWordOn(words, text) -> the words from the command word on, or none
// The command word must follow only grouping characters and bare `NAME=value` assignments (no quote, escape or substitution in a
// value). A redirect or any other prefix leaves no command word, so the segment is judged word by word.

const COMMAND_PREFIX = /^[\s({]*(?:[A-Za-z_]\w*=[\w.:/+,%@-]*\s+)*/;

export function fromCommandWordOn(words, text) {
  const prefix = COMMAND_PREFIX.exec(text)[0].length;
  const at = words.findIndex((w) => w.at >= prefix);
  return at >= 0 && words[at].at === prefix ? words.slice(at) : [];
}
