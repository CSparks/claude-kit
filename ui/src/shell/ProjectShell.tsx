// The frame of every /p/:key screen: the project head above the routed page. A project the list does not hold
// gets the head with "Project not found" and an error body; the page renders only for a known project.

import { useMemo } from 'react';
import { Outlet, useParams } from 'react-router-dom';
import { ErrorState, Loading } from '../components/AsyncState';
import { ProjectHead } from './ProjectHead';
import { useTabs } from './tabs/TabsProvider';
import type { ProjectContext } from './useProject';

const LOADING_NAME = '…';
const MISSING_NAME = 'Project not found';

export function ProjectShell() {
  const { key: routeKey = '' } = useParams<{ key: string }>();
  const { projects, loaded } = useTabs();
  const project = useMemo(() => projects.find((p) => p.key.toLowerCase() === routeKey.toLowerCase()) ?? null, [projects, routeKey]);
  const key = project?.key ?? routeKey;
  const context = useMemo<ProjectContext>(() => ({ key, project, loaded }), [key, project, loaded]);

  let name = LOADING_NAME;
  if (project) name = project.displayName ?? project.name;
  else if (loaded) name = MISSING_NAME;

  return (
    <>
      <ProjectHead hueKey={key} name={name} project={project} />
      {project && <Outlet context={context} />}
      {!project && !loaded && <Loading label="Loading the project…" />}
      {!project && loaded && <ErrorState message="This project is not registered on this machine." />}
    </>
  );
}
