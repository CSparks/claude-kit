// substitution-unread.mjs — the substitution bodies the paren readers cannot close exactly (KIT-T1971, KIT-T1973, KIT-T1975).
//   unreadSpan(body) -> true when the text between `$(` and the first closing `)` holds a form that hides a `)` from a quote-and-
//   depth reader: a `case` clause, a comment, a heredoc, a `${` its `}` has not closed (tracked by position, escaped characters and
//   quoted braces skipped), or a `${` beside any backslash or quote (an escaped or quoted brace may or may not close it). A reader then
//   takes the span to the end of the text, so everything after the opener is judged as a command (a false positive is allowed, a
//   bypass is not).

const UNREAD = /(?:^|[\s;&|(])#|\bcase\b|<</;
const PARAMETER = '${';
const ESCAPE_OR_QUOTE = /[\\'"]/;

function openParameter(body) {
  let open = 0;
  for (let i = 0; i < body.length; i++) {
    if (body[i] === '$' && body[i + 1] === '{') { open++; i++; } else if (body[i] === '}' && open) open--;
  }
  return open > 0;
}

export const unreadSpan = (body) => UNREAD.test(body) || openParameter(body) || (body.includes(PARAMETER) && ESCAPE_OR_QUOTE.test(body));
