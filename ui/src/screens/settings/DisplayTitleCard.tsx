// The display title card: the project's tab and page head name, saved through PATCH /api/projects/:key. A save announces the
// change so the tab bar and the head show the new name at once; the server's message shows when it refuses a title.

import { useState } from 'react';
import { announceProjectsChanged, patchProject, ApiError } from '../../services/api';
import type { ProjectSummary } from '../../types';

const DISPLAY_NAME_MAX = 48;

export function DisplayTitleCard({ project }: { project: ProjectSummary }) {
  const [draft, setDraft] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState('');
  const [saved, setSaved] = useState(false);

  const value = draft ?? project.displayName;

  const save = async () => {
    const title = value.trim();
    setSaving(true);
    setSaveError('');
    setSaved(false);
    try {
      await patchProject(project.key, { displayName: title });
      announceProjectsChanged();
      setDraft(title);
      setSaved(true);
    } catch (e) {
      setSaveError(e instanceof ApiError ? e.message : 'save failed');
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="sec">
      <h2>Display title</h2>
      <p>What the tab and the page head read. Ticket ids keep their prefix.</p>
      <form className="title-form" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <input
          type="text"
          aria-label="Display title"
          value={value}
          maxLength={DISPLAY_NAME_MAX}
          onChange={(e) => { setDraft(e.target.value); setSaved(false); }}
        />
        <button className="btn btn-primary" type="submit" disabled={saving || !value.trim()}>{saving ? 'Saving…' : 'Save'}</button>
      </form>
      {saved && <p className="note" role="status">Saved</p>}
      {saveError && <p className="note error" role="alert">{saveError}</p>}
    </section>
  );
}
