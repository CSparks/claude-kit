// The route table. Every route renders inside AppShell. /p/:key and everything under it renders inside ProjectShell
// (the project head); the head's page tabs are the sub-routes: Overview (the index), kanban, questions, mentions, settings.
// /p/:key/t/:id is a ticket of the project and marks no page tab. Home (/), the Overview and the Kanban fill the screen and sit
// outside the page column, and so do the Questions, Mentions and Settings screens (a project tab fixes the project, the top bar
// route leaves it free; the page column would drop the project head's outlet context). The all-boards route gets a full-bleed
// main so swimlanes claim all the width the screen offers; the other pages keep the readable centered column.

import { Outlet, Routes, Route, useLocation } from 'react-router-dom';
import { AppShell } from './shell/AppShell';
import { ProjectShell } from './shell/ProjectShell';
import AllBoards from './pages/AllBoards';
import { HomeScreen } from './screens/home/HomeScreen';
import { KanbanScreen } from './screens/kanban/KanbanScreen';
import { OverviewScreen } from './screens/overview/OverviewScreen';
import { SettingsScreen } from './screens/settings/SettingsScreen';
import TicketDetail from './pages/TicketDetail';
import { MentionsScreen } from './screens/mentions/MentionsScreen';
import { QuestionsScreen } from './screens/questions/QuestionsScreen';
import { useProject } from './shell/useProject';
import './App.css';

const BOARD_ROUTE = /^\/(all$|p\/[^/]+\/t\/)/;

function ProjectQuestions() {
  const { project } = useProject();
  return project ? <QuestionsScreen key={project.key} fixedProject={{ name: project.name, label: project.displayName }} /> : null;
}

function ProjectMentions() {
  const { project } = useProject();
  return project ? <MentionsScreen key={project.key} fixedProjectKey={project.key} /> : null;
}

function ProjectSettings() {
  const { project } = useProject();
  return project ? <SettingsScreen key={project.key} project={project} /> : null;
}

function PageColumn() {
  const { pathname } = useLocation();
  return (
    <div className={BOARD_ROUTE.test(pathname) ? 'main main--wide' : 'main'}>
      <Outlet />
    </div>
  );
}

export default function App() {
  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route path="/" element={<HomeScreen />} />
        <Route element={<PageColumn />}>
          <Route path="/all" element={<AllBoards />} />
        </Route>
        <Route path="/questions" element={<QuestionsScreen />} />
        <Route path="/mentions" element={<MentionsScreen />} />
        <Route path="/p/:key" element={<ProjectShell />}>
          <Route index element={<OverviewScreen />} />
          <Route path="kanban" element={<KanbanScreen />} />
          <Route path="questions" element={<ProjectQuestions />} />
          <Route path="mentions" element={<ProjectMentions />} />
          <Route path="settings" element={<ProjectSettings />} />
          <Route element={<PageColumn />}>
            <Route path="t/:id" element={<TicketDetail />} />
          </Route>
        </Route>
      </Route>
    </Routes>
  );
}
