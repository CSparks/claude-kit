// The project tab card: a switch that pins the project's tab so it comes back after a refresh, or lets it close with the session.

import { useTabs } from '../../shell/tabs/TabsProvider';
import type { ProjectSummary } from '../../types';

export function PinCard({ project }: { project: ProjectSummary }) {
  const { pinnedKeys, togglePin } = useTabs();
  const pinned = pinnedKeys.includes(project.key);

  return (
    <section className="sec">
      <h2>Project tab</h2>
      <p>A pinned project's tab comes back after a refresh. An unpinned one stays open until you close it or refresh.</p>
      <button type="button" role="switch" aria-checked={pinned} className={pinned ? 'sw on' : 'sw'} onClick={() => togglePin(project.key)}>
        <i />
        <b>{pinned ? 'Pinned' : 'Not pinned'}</b>
      </button>
    </section>
  );
}
