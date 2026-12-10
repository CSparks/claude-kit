// The secondary nav row (KIT-T149): the project selector, kept as its own component so the primary
// tab row (TabBar) and this control row evolve independently.

import type { ProjectSummary } from '../../types';
import { ProjectSelector } from './ProjectSelector';

interface Props {
  projects: ProjectSummary[];
}

export function SecondaryNav({ projects }: Props) {
  return (
    <div className="secondary-nav">
      <ProjectSelector projects={projects} />
    </div>
  );
}
