// The app frame: the top bar, a slot for the tabs, and the one scrolling area holding the routed page.
// The root is the `app` size container: layouts inside answer to its width, not the window's.

import type { ReactNode } from 'react';
import { Outlet } from 'react-router-dom';
import { TopBar } from './TopBar';
import './AppShell.css';

export function AppShell({ tabs }: { tabs?: ReactNode }) {
  return (
    <div className="app">
      <TopBar />
      {tabs}
      <main className="body">
        <Outlet />
      </main>
    </div>
  );
}
