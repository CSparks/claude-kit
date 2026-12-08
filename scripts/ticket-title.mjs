// ticket-title — the title to show for a ticket whose stored title is only the cut-off beginning of its body's first paragraph.
// Old tickets carry a title cut at 140 characters in the middle of a word; the files stay as they are and the reader shows the
// first sentence of the body instead.
//
//   shownTitle(title, body) -> the stored title, or the body's first sentence when the title is a cut-off beginning of it
//   mayBeCut(title)         -> whether a title is long enough, or ends in an ellipsis, to need that check (a list reads bodies only for these)

const CUT_MIN_CHARS = 100;
const SHOWN_MAX_CHARS = 300;
const ELLIPSIS = /…$/;
const SENTENCE = /^(.+?[.!?])(?=\s|$)/;

function firstParagraph(body) {
  const lines = String(body || '').replace(/^﻿/, '').split(/\r?\n/);
  const start = lines.findIndex((l) => l.trim() && !/^#{1,6}\s/.test(l.trim()));
  if (start < 0) return '';
  const end = lines.findIndex((l, i) => i > start && !l.trim());
  return lines.slice(start, end < 0 ? undefined : end).map((l) => l.trim()).join(' ');
}

/** True when a stored title is long enough, or ends in an ellipsis, to be the cut-off beginning of its body. */
export const mayBeCut = (title) => ELLIPSIS.test(String(title || '')) || String(title || '').replace(ELLIPSIS, '').trim().length >= CUT_MIN_CHARS;

export function shownTitle(title, body) {
  const stored = String(title || '');
  const beginning = stored.replace(ELLIPSIS, '').trim();
  if (!mayBeCut(stored)) return stored;
  const paragraph = firstParagraph(body);
  if (paragraph.length <= beginning.length || !paragraph.startsWith(beginning)) return stored;
  const sentence = (SENTENCE.exec(paragraph) || [])[1];
  if (sentence && sentence.length <= SHOWN_MAX_CHARS) return sentence;
  return paragraph.length <= SHOWN_MAX_CHARS ? paragraph : stored;
}
