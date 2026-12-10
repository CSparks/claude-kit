// The project tabs: which projects are open, which are pinned, and which one the route shows.
// Pinned keys persist (localStorage); the open set lives in memory, so a refresh restores the pinned tabs only.
// A route naming a project that has no tab (a deep link, a picker choice) opens one. The project list
// reloads on PROJECTS_CHANGED_EVENT so a rename or a review count shows without a reload.

import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { getProjects, PROJECTS_CHANGED_EVENT } from '../../services/api';
import { useAsync } from '../../lib/useAsync';
import { useReloadOn } from '../../lib/useReloadOn';
import { closeTab, initialTabs, orderedTabs, togglePin as flipPin, withActive } from '../../lib/tabState';
import { loadPinned, savePinned } from '../../components/nav/pinnedStore';
import type { ProjectSummary } from '../../types';

export interface ProjectTab {
  key: string;
  label: string;
  reviewCount: number;
  pinned: boolean;
  active: boolean;
}

export interface TabsApi {
  tabs: ProjectTab[];
  activeKey: string | null;
  pinnedKeys: string[];
  open(key: string): void;
  close(key: string): void;
  togglePin(key: string): void;
  projects: ProjectSummary[];
  loaded: boolean;
}

const PROJECT_ROUTE = /^\/p\/([^/]+)/;
const LOADING_LABEL = '…';
const MISSING_LABEL = 'Project not found';
const RELOAD_EVENTS = [PROJECTS_CHANGED_EVENT] as const;
const NO_PROJECTS: ProjectSummary[] = [];

// The project a path belongs to (board, settings or a ticket all map to their project), or null on a cross-project route
// or when the key holds a malformed percent escape.
export function projectKeyFromPath(pathname: string): string | null {
  const m = pathname.match(PROJECT_ROUTE);
  if (!m) return null;
  try {
    return decodeURIComponent(m[1]);
  } catch {
    return null;
  }
}

const TabsContext = createContext<TabsApi | null>(null);

export function TabsProvider({ children }: { children: ReactNode }) {
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const { data, reload } = useAsync(getProjects, []);
  useReloadOn(reload, RELOAD_EVENTS);

  const activeKey = projectKeyFromPath(pathname);
  const [state, setState] = useState(() => initialTabs(loadPinned()));
  useEffect(() => { setState((s) => withActive(s, activeKey)); }, [activeKey]);
  useEffect(() => { savePinned(state.pinned); }, [state.pinned]);
  const shown = withActive(state, activeKey);

  const open = useCallback((key: string) => navigate(`/p/${key}`), [navigate]);
  const close = useCallback((key: string) => {
    const result = closeTab(shown, key, activeKey);
    setState(result.state);
    if (result.goTo !== undefined) navigate(result.goTo === null ? '/' : `/p/${result.goTo}`);
  }, [shown, activeKey, navigate]);
  const togglePin = useCallback((key: string) => setState((s) => flipPin(s, key)), []);

  const projects = data ?? NO_PROJECTS;
  const loaded = data !== null;
  const tabs = useMemo(() => {
    const byKey = new Map(projects.map((p) => [p.key, p]));
    return orderedTabs(shown).map(({ key, pinned }): ProjectTab => {
      const project = byKey.get(key);
      return {
        key,
        label: project ? project.displayName : (loaded ? MISSING_LABEL : LOADING_LABEL),
        reviewCount: project?.reviewCount ?? 0,
        pinned,
        active: key === activeKey,
      };
    });
  }, [shown, projects, loaded, activeKey]);

  const value = useMemo<TabsApi>(
    () => ({ tabs, activeKey, pinnedKeys: shown.pinned, open, close, togglePin, projects, loaded }),
    [tabs, activeKey, shown.pinned, open, close, togglePin, projects, loaded],
  );
  return <TabsContext.Provider value={value}>{children}</TabsContext.Provider>;
}

export function useTabs(): TabsApi {
  const api = useContext(TabsContext);
  if (!api) throw new Error('useTabs needs a TabsProvider above it');
  return api;
}
