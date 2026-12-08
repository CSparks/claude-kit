// /questions (KIT-D185): the maintainer's questions from every session and project, each with its answers. Open questions
// come first, then answered ones newest first; answers not yet seen carry a NEW mark. A project filter, a status filter and a
// text search narrow the list. The list reloads when the server reports a change, and answers on screen count as seen after a
// short dwell, on disk, so every count agrees. Question and answer text is shown as text, never as markup.

import { useEffect, useState } from 'react';
import { getQuestions, markQuestionsSeen } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { useQuestionCounts } from '../lib/useQuestionCounts';
import { Loading, ErrorState } from '../components/AsyncState';
import type { Question } from '../types';
import './Questions.css';

const SEEN_DWELL_MS = 8000;
const STATUS_CHOICES: Array<[string, string]> = [['', 'Open and answered'], ['open', 'Open'], ['unseen', 'Answers not yet seen'], ['answered', 'Answered'], ['dismissed', 'Dismissed'], ['all', 'Everything']];

const when = (iso: string) => new Date(iso).toLocaleString();
const newestAnswerAt = (q: Question) => q.answers[q.answers.length - 1]?.at ?? '';

function Card({ question }: { question: Question }) {
  return (
    <article className={`question-card question-card--${question.status}${question.unseen ? ' question-card--new' : ''}`} id={question.id}>
      <p className="question-words">
        {question.unseen && <span className="question-new">NEW</span>}
        {question.words}
      </p>
      <p className="question-meta">{question.projectName} · asked {when(question.asked)} · {question.status}</p>
      {question.answers.map((a) => (
        <div className="question-answer" key={a.at}>
          <p className="question-answer-text">{a.text}</p>
          <p className="question-meta">answered {when(a.at)}</p>
        </div>
      ))}
      {question.status === 'open' && <p className="question-waiting">No answer yet.</p>}
      {question.dismissed && <p className="question-meta">Not a question: {question.dismissed.reason}</p>}
      {question.message !== question.words && (
        <details className="question-message">
          <summary>The whole message</summary>
          <p>{question.message}</p>
        </details>
      )}
    </article>
  );
}

export default function Questions() {
  const [project, setProject] = useState('');
  const [status, setStatus] = useState('');
  const [text, setText] = useState('');
  const counts = useQuestionCounts();
  const { data, loading, error, reload } = useAsync(() => getQuestions({ project, status, q: text }), [project, status, text]);
  const changed = counts ? `${counts.total}:${counts.open}:${counts.answered}:${counts.unseen}:${counts.dismissed}` : '';

  useEffect(() => { if (changed) reload(); }, [changed, reload]);

  const upTo = (data?.records ?? []).filter((q) => q.unseen).map(newestAnswerAt).sort().pop() ?? '';
  useEffect(() => {
    if (!upTo) return undefined;
    const timer = setTimeout(() => { if (document.visibilityState === 'visible') void markQuestionsSeen(upTo).catch(() => undefined); }, SEEN_DWELL_MS);
    return () => clearTimeout(timer);
  }, [upTo]);

  if (loading && !data) return <Loading label="Loading your questions…" />;
  if (error && !data) return <ErrorState message={error} onRetry={reload} />;
  const view = data;
  if (!view) return <ErrorState message="No questions data" />;

  return (
    <div className="questions-page">
      <header className="page-header">
        <h1>Your questions</h1>
        <p className="page-sub">
          {view.counts.open} open · {view.counts.unseen} answers not yet seen · {view.counts.total} in all
        </p>
      </header>
      <div className="questions-filters">
        <label>Project
          <select value={project} onChange={(e) => setProject(e.target.value)}>
            <option value="">All projects</option>
            {view.projects.map((p) => <option key={p.name} value={p.name}>{p.label} ({p.open} open of {p.total})</option>)}
          </select>
        </label>
        <label>Show
          <select value={status} onChange={(e) => setStatus(e.target.value)}>
            {STATUS_CHOICES.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <label>Search
          <input type="search" value={text} onChange={(e) => setText(e.target.value)} placeholder="words in a question or answer" />
        </label>
      </div>
      {view.records.length === 0 ? (
        <div className="empty-state">No questions match.</div>
      ) : (
        <div className="questions-list">{view.records.map((q) => <Card key={q.id} question={q} />)}</div>
      )}
    </div>
  );
}
