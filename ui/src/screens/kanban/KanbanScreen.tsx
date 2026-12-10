// The project Kanban (/p/:key/kanban): four lanes (To do, In progress, Waiting on you, Done). Wide screens show the lanes side by
// side and take drops on a column; narrow screens show one lane (held in `?lane=`, default Waiting on you) under four lane
// buttons that take drops too. Every card outside Done also has a Move button. Done lists what closed in the last day.

import { useMemo, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { LANES, STATUS_LABELS } from '../../lib/lanes';
import { useProject } from '../../shell/useProject';
import type { ProjectSummary, TicketListItem } from '../../types';
import { buildLanes } from './buildLanes';
import { KanbanColumn } from './KanbanColumn';
import { KanbanToolbar, type TypeFilter } from './KanbanToolbar';
import { LaneButtons } from './LaneButtons';
import { ReasonDialog } from './ReasonDialog';
import { useBoardMoves } from './useBoardMoves';
import { useBoardTickets } from './useBoardTickets';
import { useLaneDrop } from './useLaneDrop';
import './Kanban.css';

const DEFAULT_LANE = 'review';
const LANE_PARAM = 'lane';

function Kanban({ projectKey, project }: { projectKey: string; project: ProjectSummary }) {
  const { tickets, loading, error, reload } = useBoardTickets(projectKey);
  const moves = useBoardMoves(projectKey, reload, tickets);
  const [params, setParams] = useSearchParams();
  const [type, setType] = useState<TypeFilter>('all');
  const [find, setFind] = useState('');
  const requested = params.get(LANE_PARAM) ?? DEFAULT_LANE;
  const current = LANES.some((l) => l.status === requested) ? requested : DEFAULT_LANE;
  const { laneOf, request } = moves;

  const lanes = useMemo(
    () => buildLanes({ tickets, priorities: project.priorities, laneOf, type, find }),
    [tickets, project.priorities, laneOf, type, find],
  );
  const drop = useLaneDrop((id, to) => {
    const ticket = tickets.find((t) => t.id === id);
    if (ticket) request(ticket, to);
  });

  if (loading) return <Loading label="Loading the board…" />;
  if (error) return <ErrorState message={error} onRetry={reload} />;

  const pickLane = (status: string) => setParams({ [LANE_PARAM]: status }, { replace: true });
  const move = (ticket: TicketListItem, to: string) => request(ticket, to);

  return (
    <div className="kbs">
      <KanbanToolbar type={type} find={find} onType={setType} onFind={setFind} />
      <LaneButtons lanes={lanes.map(({ lane, tickets: cards }) => ({ lane, count: cards.length }))} current={current} drop={drop} onPick={pickLane} />
      <div className="kb">
        {lanes.map(({ lane, tickets: cards }) => (
          <KanbanColumn key={lane.status} lane={lane} tickets={cards} projectKey={projectKey} movable shown={lane.status === current} drop={drop} onMove={move} />
        ))}
      </div>
      {moves.reasonFor && (
        <ReasonDialog
          ticketId={moves.reasonFor.ticket.id}
          toLabel={STATUS_LABELS[moves.reasonFor.to]}
          onCancel={moves.cancel}
          onConfirm={moves.confirm}
        />
      )}
    </div>
  );
}

export function KanbanScreen() {
  const { key, project } = useProject();
  return project ? <Kanban key={key} projectKey={key} project={project} /> : null;
}
