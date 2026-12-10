// A ticket's Notes as a readable log: each entry is its own block with the author and date as a small label above
// the formatted markdown body. A long entry folds to its first lines until opened.

import { useState } from 'react';
import { noteEntries, type NoteEntry } from '../../lib/noteEntries';
import { Markdown } from '../Markdown';
import './NotesLog.css';

const FOLD_OVER_CHARS = 420;

function Entry({ entry }: { entry: NoteEntry }) {
  const long = entry.body.length > FOLD_OVER_CHARS;
  const [open, setOpen] = useState(false);
  return (
    <div className="note-entry">
      {entry.label && <div className="note-label">{entry.label}</div>}
      <div className={long && !open ? 'note-body folded' : 'note-body'}>
        <Markdown text={entry.body} />
      </div>
      {long && (
        <button type="button" className="note-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'Show less' : 'Show more'}
        </button>
      )}
    </div>
  );
}

export function NotesLog({ notes }: { notes: string }) {
  return (
    <div className="notes-log">
      {noteEntries(notes).map((e, i) => <Entry key={i} entry={e} />)}
    </div>
  );
}
