// The app frame: the top bar, the project tab bar (and on a phone the project switcher), and the one scrolling area
// holding the routed page. The root is the `app` size container: layouts inside answer to its width, not the window's.
// The toast host sits inside the frame, so a toast floats over the bottom of the app.

import { Outlet } from 'react-router-dom';
import { PhoneSwitcher } from './tabs/PhoneSwitcher';
import { ProjectTabBar } from './tabs/ProjectTabBar';
import { TabsProvider } from './tabs/TabsProvider';
import { ToastProvider } from './Toast';
import { TopBar } from './TopBar';
import './AppShell.css';

export function AppShell() {
  return (
    <TabsProvider>
      <div className="app">
        <ToastProvider>
          <TopBar />
          <ProjectTabBar />
          <PhoneSwitcher />
          <main className="body">
            <Outlet />
          </main>
        </ToastProvider>
      </div>
    </TabsProvider>
  );
}
