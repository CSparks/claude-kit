// The app frame: the top bar, the project tab bar (and on a phone the project switcher), and the one scrolling area
// holding the routed page. The root is the `app` size container: layouts inside answer to its width, not the window's.

import { Outlet } from 'react-router-dom';
import { PhoneSwitcher } from './tabs/PhoneSwitcher';
import { ProjectTabBar } from './tabs/ProjectTabBar';
import { TabsProvider } from './tabs/TabsProvider';
import { TopBar } from './TopBar';
import './AppShell.css';

export function AppShell() {
  return (
    <TabsProvider>
      <div className="app">
        <TopBar />
        <ProjectTabBar />
        <PhoneSwitcher />
        <main className="body">
          <Outlet />
        </main>
      </div>
    </TabsProvider>
  );
}
