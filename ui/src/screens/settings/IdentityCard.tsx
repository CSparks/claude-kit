// The identity card: the project's folder name, read only. The project key is never shown.

import type { ProjectSummary } from '../../types';

export function IdentityCard({ project }: { project: ProjectSummary }) {
  return (
    <section className="sec">
      <h2>Identity</h2>
      <p>Read only. Set when the project was adopted.</p>
      <div className="chips"><span className="chip mono">{project.name}</span></div>
    </section>
  );
}
