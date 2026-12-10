// The route table (KIT-D044 phase-1 screens): / = the cross-project waiting board (landing),
// /all = every project's kanban stacked (KIT-T144), /p/:key = a project's kanban, /p/:key/t/:id =
// ticket detail. Every route renders inside AppShell. Board routes (/all, /p/:key) get a full-bleed
// main so swimlanes claim all the width the screen offers (KIT-T144); detail + waiting keep the
// readable centered column.

import { Outlet, Routes, Route, useLocation } from 'react-router-dom';
import { NavBar } from './components/nav/NavBar';
import { AppShell } from './shell/AppShell';
import WaitingBoard from './pages/WaitingBoard';
import AllBoards from './pages/AllBoards';
import ProjectBoard from './pages/ProjectBoard';
import ProjectSettings from './pages/ProjectSettings';
import TicketDetail from './pages/TicketDetail';
import Mentions from './pages/Mentions';
import Questions from './pages/Questions';
import './App.css';

// Board routes render full-width: /all and a single project board (/p/:key), but NOT ticket detail
// (/p/:key/t/:id) which stays a readable column.
function isBoardRoute(pathname: string): boolean {
  return pathname === '/all' || /^\/p\/[^/]+$/.test(pathname);
}

function PageColumn() {
  const { pathname } = useLocation();
  return (
    <div className={isBoardRoute(pathname) ? 'main main--wide' : 'main'}>
      <Outlet />
    </div>
  );
}

export default function App() {
  return (
    <Routes>
      <Route element={<AppShell tabs={<NavBar />} />}>
        <Route element={<PageColumn />}>
          <Route path="/" element={<WaitingBoard />} />
          <Route path="/all" element={<AllBoards />} />
          <Route path="/mentions" element={<Mentions />} />
          <Route path="/questions" element={<Questions />} />
          <Route path="/p/:key" element={<ProjectBoard />} />
          <Route path="/p/:key/settings" element={<ProjectSettings />} />
          <Route path="/p/:key/t/:id" element={<TicketDetail />} />
        </Route>
      </Route>
    </Routes>
  );
}
