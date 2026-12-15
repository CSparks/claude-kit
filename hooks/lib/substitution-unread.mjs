// substitution-unread.mjs — the substitution bodies the paren readers cannot close exactly (KIT-T1971, KIT-T1973).
//   unreadSpan(body) -> true when the text between `$(` and the first closing `)` holds a form that hides a `)` from a quote-and-
//   depth reader: a `case` clause, a comment, a heredoc, or a `${` its `}` has not closed (tracked by position: a `}` with no open
//   `${` closes nothing). A reader then takes the span to the end of the text, so everything after the opener is judged as a command
//   (a false positive is allowed, a bypass is not).

const UNREAD = /(?:^|[\s;&|(])#|\bcase\b|<</;

function openParameter(body) {
  let open = 0;
  for (let i = 0; i < body.length; i++) {
    if (body[i] === '$' && body[i + 1] === '{') { open++; i++; } else if (body[i] === '}' && open) open--;
  }
  return open > 0;
}

export const unreadSpan = (body) => UNREAD.test(body) || openParameter(body);
