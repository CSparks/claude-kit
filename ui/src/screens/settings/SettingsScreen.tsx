// The Settings tab of a project: five cards in one, two or three columns by the width of the screen. The project comes from
// the project head's context; the cards edit its display title and tab pin and list its configured types and priorities.

import { DisplayTitleCard } from './DisplayTitleCard';
import { IdentityCard } from './IdentityCard';
import { PinCard } from './PinCard';
import { TaxonomyCard } from './TaxonomyCard';
import type { ProjectSummary } from '../../types';
import './Settings.css';

export function SettingsScreen({ project }: { project: ProjectSummary }) {
  return (
    <div className="set page-col">
      <DisplayTitleCard project={project} />
      <PinCard project={project} />
      <TaxonomyCard title="Ticket types" about="The kinds of ticket this project files, from its config." values={project.types} />
      <TaxonomyCard title="Priorities" about="Highest first. The colored edge on a ticket row shows it." values={project.priorities} edge />
      <IdentityCard project={project} />
    </div>
  );
}
