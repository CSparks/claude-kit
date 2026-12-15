// substitution-unread.mjs — the substitution bodies the paren readers cannot close exactly (KIT-T1971).
//   unreadSpan(body) -> true when the text between `$(` and the first closing `)` holds a form that hides a `)` from a quote-and-
//   depth reader: a `case` clause, a comment, or a `${` that its `}` has not closed. A reader then takes the span to the end of the
//   text, so everything after the opener is judged as a command (a false positive is allowed, a bypass is not).

const UNREAD = /(?:^|[\s;&|(])#|\bcase\b/;
const count = (text, char) => text.split(char).length - 1;

export const unreadSpan = (body) => UNREAD.test(body) || count(body, '{') > count(body, '}');
