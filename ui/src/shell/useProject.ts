// The project a project screen shows, read from the Outlet context of ProjectShell.
// `key` is the registered key (the route's key until the project list loads); `project` is null while loading or when the key is unknown.

import { useOutletContext } from 'react-router-dom';
import type { ProjectSummary } from '../types';

export interface ProjectContext {
  key: string;
  project: ProjectSummary | null;
  loaded: boolean;
}

export function useProject(): ProjectContext {
  return useOutletContext<ProjectContext>();
}
