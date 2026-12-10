// The list pane: one row per question (status, an ink dot while its newest answer is unseen, how long ago, the words asked) and the
// pager. The row the address selects also holds its thread, which only a narrow screen shows. A click on a row selects it.

import type { ReactNode } from 'react';
import { Highlight } from '../../components/Highlight';
import { relativeTime } from '../../lib/time';
import type { Question } from '../../types';
import { QuestionBody } from './QuestionThread';

interface Props {
  records: Question[];
  total: number;
  selectedId: string;
  needle: string;
  showProject: boolean;
  onSelect: (id: string) => void;
  pager: ReactNode;
}

function Row({ question, selected, needle, showProject, onSelect }: { question: Question; selected: boolean; needle: string; showProject: boolean; onSelect: (id: string) => void }) {
  const className = ['qrow', selected && 'sel', question.unseen && 'unread'].filter(Boolean).join(' ');
  return (
    <div className={className} id={question.id}>
      <button type="button" className="qhead" aria-expanded={selected} onClick={() => onSelect(question.id)}>
        <span className="meta">
          <span className={`stat ${question.status}`}>{question.status}</span>
          {question.unseen && <span className="mk new" role="img" aria-label="New answer" />}
          {showProject && <span className="proj">{question.projectName}</span>}
          <span className="age">{relativeTime(question.asked)}</span>
        </span>
        <span className="question-words"><Highlight text={question.words} needle={needle} /></span>
      </button>
      {selected && <div className="inl"><QuestionBody question={question} needle={needle} /></div>}
    </div>
  );
}

export function QuestionList({ records, total, selectedId, needle, showProject, onSelect, pager }: Props) {
  return (
    <section className="panel qlist">
      <div className="ph"><h2>Your questions</h2><span className="n">{total}</span></div>
      <div className="list">
        {records.length === 0 && <div className="empty">No questions match.</div>}
        {records.map((q) => <Row key={q.id} question={q} selected={q.id === selectedId} needle={needle} showProject={showProject} onSelect={onSelect} />)}
      </div>
      {pager}
    </section>
  );
}
