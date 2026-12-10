// Renders markdown text as formatted content (GitHub flavour: lists, tables, code, links). A single newline is a
// line break, since the stores hold prose written line by line. Raw HTML in the text is never rendered.

import ReactMarkdown from 'react-markdown';
import remarkBreaks from 'remark-breaks';
import remarkGfm from 'remark-gfm';
import './Markdown.css';

export function Markdown({ text, className }: { text: string; className?: string }) {
  return (
    <div className={className ? `md ${className}` : 'md'}>
      <ReactMarkdown remarkPlugins={[remarkGfm, remarkBreaks]}>{text}</ReactMarkdown>
    </div>
  );
}
