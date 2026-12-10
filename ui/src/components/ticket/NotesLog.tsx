// A ticket's Notes as a readable log: each entry is its own block with the author and date as a small label above
// the formatted markdown body. A long entry folds to its first lines until opened.

import { useState } from 'react';
import { noteEntries, type NoteEntry } from '../../lib/noteEntries';
import { Markdown } from '../Markdown';
import './NotesLog.css';

const FOLD_OVER_CHARS = 420;
const RECENT_ENTRIES = 3;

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
  const entries = noteEntries(notes);
  const [showAll, setShowAll] = useState(false);
  const hidden = showAll ? 0 : Math.max(0, entries.length - RECENT_ENTRIES);
  return (
    <div className="notes-log">
      {entries.length > RECENT_ENTRIES && (
        <button type="button" className="note-more" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>
          {showAll ? 'Show only the latest notes' : `Show ${hidden} earlier notes`}
        </button>
      )}
      {entries.slice(hidden).map((e, i) => <Entry key={hidden + i} entry={e} />)}
    </div>
  );
}
