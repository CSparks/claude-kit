// The route table. Every route renders inside AppShell. /p/:key and everything under it renders inside ProjectShell
// (the project head); the head's page tabs are the sub-routes: Overview (the index), kanban, questions, mentions, settings.
// /p/:key/t/:id is a ticket of the project and marks no page tab. The Overview and the Kanban fill the screen and sit outside
// the page column, and so do the Questions screens (a project tab fixes the project, the top bar route leaves it free). The all-boards route gets a full-bleed main so swimlanes claim all the width the screen offers; the other
// pages keep the readable centered column.

import { Outlet, Routes, Route, useLocation } from 'react-router-dom';
import { AppShell } from './shell/AppShell';
import { ProjectShell } from './shell/ProjectShell';
import WaitingBoard from './pages/WaitingBoard';
import AllBoards from './pages/AllBoards';
import { KanbanScreen } from './screens/kanban/KanbanScreen';
import { OverviewScreen } from './screens/overview/OverviewScreen';
import ProjectSettings from './pages/ProjectSettings';
import TicketDetail from './pages/TicketDetail';
import Mentions from './pages/Mentions';
import { QuestionsScreen } from './screens/questions/QuestionsScreen';
import { useProject } from './shell/useProject';
import './App.css';

const BOARD_ROUTE = /^\/all$/;

function ProjectQuestions() {
  const { project } = useProject();
  return project ? <QuestionsScreen key={project.key} fixedProject={{ name: project.name, label: project.displayName }} /> : null;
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
        <Route element={<PageColumn />}>
          <Route path="/" element={<WaitingBoard />} />
          <Route path="/all" element={<AllBoards />} />
          <Route path="/mentions" element={<Mentions />} />
        </Route>
        <Route path="/questions" element={<QuestionsScreen />} />
        <Route path="/p/:key" element={<ProjectShell />}>
          <Route index element={<OverviewScreen />} />
          <Route path="kanban" element={<KanbanScreen />} />
          <Route path="questions" element={<ProjectQuestions />} />
          <Route element={<PageColumn />}>
            <Route path="mentions" element={<Mentions />} />
            <Route path="settings" element={<ProjectSettings />} />
            <Route path="t/:id" element={<TicketDetail />} />
          </Route>
        </Route>
      </Route>
    </Routes>
  );
}
