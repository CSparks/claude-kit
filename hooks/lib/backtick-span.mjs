// backtick-span.mjs — one backtick substitution as the shell reads it (KIT-T1973).
//   backtickSpan(text, from) -> { body, end }   `from` is the index after the opening backtick; `end` the index of the closing one (the
//   text length when none closes). The body has its escapes undone (`\`` `\\` `\$`), as bash does before it runs it, so a backtick
//   substitution nested inside another reads as one.

const ESCAPED = /\\([`\\$])/g;

export function backtickSpan(text, from) {
  let end = from;
  while (end < text.length && text[end] !== '`') end += text[end] === '\\' ? 2 : 1;
  end = Math.min(end, text.length);
  return { body: text.slice(from, end).replace(ESCAPED, '$1'), end };
}
