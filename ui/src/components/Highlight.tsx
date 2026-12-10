// Text with every occurrence of the search words marked. The text is drawn as text, never as markup.

import './Highlight.css';

export function Highlight({ text, needle }: { text: string; needle: string }) {
  const word = needle.trim().toLowerCase();
  if (!word) return <>{text}</>;
  const lower = text.toLowerCase();
  const parts: Array<{ text: string; hit: boolean }> = [];
  let at = 0;
  for (let found = lower.indexOf(word); found !== -1; found = lower.indexOf(word, at)) {
    if (found > at) parts.push({ text: text.slice(at, found), hit: false });
    parts.push({ text: text.slice(found, found + word.length), hit: true });
    at = found + word.length;
  }
  if (at < text.length) parts.push({ text: text.slice(at), hit: false });
  return <>{parts.map((p, i) => (p.hit ? <mark key={i} className="search-hit">{p.text}</mark> : <span key={i}>{p.text}</span>))}</>;
}
