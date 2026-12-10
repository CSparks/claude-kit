// The project Overview (/p/:key): a summary line over five panels. Waiting on you leads; Questions and Mentions list what is
// new; In progress and Up next show the rest of the board. "See all" links open the Kanban lane, the questions or the mentions.

import { useMemo } from 'react';
import { ErrorState, Loading } from '../../components/AsyncState';
import { NARROW_ROWS, overviewPanels, summarize } from '../../lib/overview';
import { useProject } from '../../shell/useProject';
import type { ProjectSummary, TicketListItem } from '../../types';
import { MentionRow } from './MentionRow';
import { OverviewPanel } from './OverviewPanel';
import { QuestionRow } from './QuestionRow';
import { SummaryLine } from './SummaryLine';
import { TicketRow } from './TicketRow';
import { useOverviewData } from './useOverviewData';
import './Overview.css';

function Overview({ projectKey, project }: { projectKey: string; project: ProjectSummary }) {
  const data = useOverviewData(projectKey, project.name);
  const { tickets, questions, mentions } = data;
  const panels = useMemo(
    () => overviewPanels({ tickets, priorities: project.priorities, questions, mentions }),
    [tickets, project.priorities, questions, mentions],
  );
  if (data.loading) return <Loading label="Loading the overview…" />;
  if (data.error) return <ErrorState message={data.error} onRetry={data.reload} />;

  const base = `/p/${projectKey}`;
  const kanban = (lane: string) => ({ to: `${base}/kanban?lane=${lane}`, noun: 'in Kanban' });
  const ticketRow = (lead: boolean) => (ticket: TicketListItem, over: boolean) => (
    <TicketRow key={ticket.id} projectKey={projectKey} ticket={ticket} lead={lead} over={over} />
  );

  return (
    <div className="ov page-col">
      <SummaryLine {...summarize(tickets)} />
      <div className="cols">
        <OverviewPanel area="a-wait" title="Waiting on you" items={panels.waiting} cap={NARROW_ROWS.lead} seeAll={kanban('review')} row={ticketRow(true)} />
        <OverviewPanel
          area="a-ques" title="Questions" items={panels.questions} cap={NARROW_ROWS.other} seeAll={{ to: `${base}/questions`, noun: 'questions' }}
          row={(question, over) => <QuestionRow key={question.id} projectKey={projectKey} question={question} over={over} />}
        />
        <OverviewPanel
          area="a-ment" title="Mentions" items={panels.mentions} cap={NARROW_ROWS.other} seeAll={{ to: `${base}/mentions`, noun: 'mentions' }}
          row={(mention, over) => <MentionRow key={mention.ref} projectKey={projectKey} mention={mention} over={over} />}
        />
        <OverviewPanel area="a-doing" title="In progress" items={panels.doing} cap={NARROW_ROWS.other} seeAll={kanban('doing')} row={ticketRow(false)} />
        <OverviewPanel area="a-next" title="Up next" items={panels.next} cap={NARROW_ROWS.other} seeAll={kanban('todo')} row={ticketRow(false)} />
      </div>
    </div>
  );
}

export function OverviewScreen() {
  const { key, project } = useProject();
  return project ? <Overview key={key} projectKey={key} project={project} /> : null;
}
