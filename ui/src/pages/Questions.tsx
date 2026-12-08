// /questions: the maintainer's questions from every session and project, each with its answers, one page at a time. Open
// questions come first, then answered ones newest first; answers not yet seen carry a NEW mark. The project filter, the status
// filter, the search (over every question, message and answer, on all pages) and the number of rows per page are on screen from
// the first moment; page, filters and search live in the address, and the rows per page are remembered in the browser. A question
// recorded while the page is open shows as "N new" to click and never moves the page. Answers on screen count as seen after a
// short dwell, on disk, so every count agrees. Question and answer text is shown as text, never as markup.

import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { getQuestions, markQuestionsSeen } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { useQuestionCounts } from '../lib/useQuestionCounts';
import { Loading, ErrorState } from '../components/AsyncState';
import { Pager } from '../components/Pager';
import { Highlight } from '../components/Highlight';
import type { Question } from '../types';
import './Questions.css';

const SEEN_DWELL_MS = 8000;
const SEARCH_DELAY_MS = 250;
const PAGE_SIZES = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE = 25;
const SIZE_KEY = 'kit:questions-page-size';
const STATUS_CHOICES: Array<[string, string]> = [['', 'Open and answered'], ['open', 'Open'], ['unseen', 'Answers not yet seen'], ['answered', 'Answered'], ['dismissed', 'Dismissed'], ['all', 'Everything']];

const when = (iso: string) => new Date(iso).toLocaleString();
const newestAnswerAt = (q: Question) => q.answers[q.answers.length - 1]?.at ?? '';
const count = (n: number, noun: string) => `${n} ${noun}${n === 1 ? '' : 's'}`;

function savedSize(): number {
  const size = Number(localStorage.getItem(SIZE_KEY));
  return PAGE_SIZES.includes(size) ? size : DEFAULT_PAGE_SIZE;
}

function Answer({ answer, needle }: { answer: Question['answers'][number]; needle: string }) {
  return (
    <div className="question-answer">
      <p className="question-answer-text"><Highlight text={answer.text} needle={needle} /></p>
      <p className="question-meta">answered {when(answer.at)}</p>
    </div>
  );
}

function Card({ question, needle }: { question: Question; needle: string }) {
  const newest = question.answers[question.answers.length - 1];
  const earlier = question.answers.slice(0, -1).reverse();
  return (
    <article className={`question-card question-card--${question.status}${question.unseen ? ' question-card--new' : ''}`} id={question.id}>
      <p className="question-words">
        {question.unseen && <span className="question-new">NEW</span>}
        <Highlight text={question.words} needle={needle} />
      </p>
      <p className="question-meta">{question.projectName} · asked {when(question.asked)} · {question.status}</p>
      {newest && <Answer answer={newest} needle={needle} />}
      {earlier.length > 0 && (
        <details className="question-earlier" open={earlier.some((a) => needle && a.text.toLowerCase().includes(needle.trim().toLowerCase()))}>
          <summary>Earlier answers ({earlier.length})</summary>
          {earlier.map((a) => <Answer key={a.at} answer={a} needle={needle} />)}
        </details>
      )}
      {question.status === 'open' && <p className="question-waiting">No answer yet.</p>}
      {question.dismissed && <p className="question-meta">Not a question: {question.dismissed.reason}</p>}
      {question.message !== question.words && (
        <details className="question-message">
          <summary>The whole message</summary>
          <p><Highlight text={question.message} needle={needle} /></p>
        </details>
      )}
    </article>
  );
}

export default function Questions() {
  const [params, setParams] = useSearchParams();
  const project = params.get('project') ?? '';
  const status = params.get('status') ?? '';
  const search = params.get('q') ?? '';
  const page = Math.max(1, Number(params.get('page')) || 1);
  const pageSize = PAGE_SIZES.includes(Number(params.get('size'))) ? Number(params.get('size')) : savedSize();
  const [typed, setTyped] = useState(search);
  const counts = useQuestionCounts();
  const { data, loading, error, reload } = useAsync(
    () => getQuestions({ project, status, q: search, page, pageSize }),
    [project, status, search, page, pageSize],
  );

  const change = (next: Record<string, string>) => setParams((old) => {
    const merged = new URLSearchParams(old);
    for (const [key, value] of Object.entries(next)) (value ? merged.set(key, value) : merged.delete(key));
    return merged;
  }, { replace: true });
  const filterBy = (key: string, value: string) => change({ [key]: value, page: '' });

  useEffect(() => {
    if (typed === search) return undefined;
    const timer = setTimeout(() => filterBy('q', typed), SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [typed, search]);

  const loadedTotal = data?.counts.total ?? 0;
  const arrived = data && counts ? counts.total - loadedTotal : 0;
  const shape = counts ? `${counts.open}:${counts.answered}:${counts.unseen}:${counts.dismissed}` : '';
  const loadedShape = data ? `${data.counts.open}:${data.counts.answered}:${data.counts.unseen}:${data.counts.dismissed}` : '';
  useEffect(() => { if (data && shape && arrived <= 0 && shape !== loadedShape) reload(); }, [shape, loadedShape, arrived, data, reload]);

  const upTo = (data?.records ?? []).filter((q) => q.unseen).map(newestAnswerAt).sort().pop() ?? '';
  useEffect(() => {
    if (!upTo) return undefined;
    const timer = setTimeout(() => { if (document.visibilityState === 'visible') void markQuestionsSeen(upTo).catch(() => undefined); }, SEEN_DWELL_MS);
    return () => clearTimeout(timer);
  }, [upTo]);

  const setSize = (size: number) => { localStorage.setItem(SIZE_KEY, String(size)); change({ size: String(size), page: '' }); };
  const showNew = () => { change({ page: '' }); reload(); };
  const projects = data?.projects ?? [];
  const known = projects.some((p) => p.name === project);

  return (
    <div className="questions-page">
      <header className="page-header">
        <h1>Your questions</h1>
        <p className="page-sub">
          {data ? `${data.counts.open} open · ${count(data.counts.unseen, 'answer')} not yet seen · ${data.counts.total} in all` : 'Loading the counts…'}
        </p>
      </header>
      <div className="questions-filters">
        <label>Search
          <input className="input" type="search" value={typed} onChange={(e) => setTyped(e.target.value)} placeholder="words in a question or an answer" autoFocus />
        </label>
        <label>Project
          <select className="input" value={project} onChange={(e) => filterBy('project', e.target.value)}>
            <option value="">All projects</option>
            {project && !known && <option value={project}>{project}</option>}
            {projects.map((p) => <option key={p.name} value={p.name}>{p.label} ({p.open} open of {p.total})</option>)}
          </select>
        </label>
        <label>Show
          <select className="input" value={status} onChange={(e) => filterBy('status', e.target.value)}>
            {STATUS_CHOICES.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
      </div>
      {arrived > 0 && <button className="btn btn-primary questions-new" onClick={showNew}>{arrived} new, show them</button>}
      {error && !data && <ErrorState message={error} onRetry={reload} />}
      {loading && !data && <Loading label="Loading your questions…" />}
      {data && (
        <>
          <Pager page={data.page} pages={data.pages} total={data.total} pageSize={data.pageSize} sizes={PAGE_SIZES} onPage={(next) => change({ page: next > 1 ? String(next) : '' })} onSize={setSize} />
          {data.records.length === 0 ? (
            <div className="empty-state">No questions match.</div>
          ) : (
            <div className="questions-list">{data.records.map((q) => <Card key={q.id} question={q} needle={search} />)}</div>
          )}
          {data.pages > 1 && <Pager page={data.page} pages={data.pages} total={data.total} pageSize={data.pageSize} sizes={PAGE_SIZES} onPage={(next) => change({ page: next > 1 ? String(next) : '' })} onSize={setSize} />}
        </>
      )}
    </div>
  );
}
