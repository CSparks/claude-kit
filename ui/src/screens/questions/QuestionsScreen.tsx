// The Questions screen, one component for two places: a project tab fixes the project (`fixedProject`; every request sends its
// folder name and there is no project control) and the top bar page leaves it free. One centered column in FAQ style: each
// question as a heading with its answers under it, the next page loading as the reader nears the end. Search, status and project
// live in the address. A question recorded while the screen is open shows as "N new" to click and never moves the page.

import { useEffect, useMemo, useRef } from 'react';
import { useSearchParams } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { QuestionFaq } from './QuestionFaq';
import { QuestionFilters } from './QuestionFilters';
import { useMoreQuestions } from './useMoreQuestions';
import { useQuestionsData } from './useQuestionsData';
import './Questions.css';

const PAGE_SIZE = 25;
const NEAR_END_PX = 600;

export interface FixedProject {
  name: string;
  label: string;
}

export function QuestionsScreen({ fixedProject }: { fixedProject?: FixedProject }) {
  const [params, setParams] = useSearchParams();
  const project = fixedProject ? fixedProject.name : params.get('project') ?? '';
  const status = params.get('status') ?? '';
  const search = params.get('q') ?? '';
  const { data, loading, error, reload, arrived } = useQuestionsData({ project, status, q: search, page: 1, pageSize: PAGE_SIZE });
  const filter = useMemo(() => ({ project, status, q: search, pageSize: PAGE_SIZE }), [project, status, search]);
  const { extra, more, busy, loadMore } = useMoreQuestions(data, filter);
  const end = useRef<HTMLDivElement>(null);

  const change = (next: Record<string, string>) => setParams((old) => {
    const merged = new URLSearchParams(old);
    for (const [key, value] of Object.entries(next)) (value ? merged.set(key, value) : merged.delete(key));
    return merged;
  }, { replace: true });
  const showNew = () => { reload(); };

  useEffect(() => {
    const el = end.current;
    if (!el || !more) return undefined;
    const watch = new IntersectionObserver((hits) => { if (hits.some((h) => h.isIntersecting)) loadMore(); }, { rootMargin: `${NEAR_END_PX}px` });
    watch.observe(el);
    return () => watch.disconnect();
  }, [more, loadMore, extra.length]);

  const records = [...(data?.records ?? []), ...extra];
  return (
    <div className="qs page-col">
      <QuestionFilters search={search} status={status} project={project} projects={data?.projects ?? []} projectFree={!fixedProject} onChange={change} />
      {arrived > 0 && <button className="btn btn-primary questions-new" onClick={showNew}>{arrived} new, show them</button>}
      {error && !data && <ErrorState message={error} onRetry={reload} />}
      {loading && !data && <Loading label="Loading your questions…" />}
      {data && (
        <div className="faqs">
          {records.length === 0 && <p className="muted">No questions match.</p>}
          {records.map((q) => <QuestionFaq key={q.id} question={q} needle={search} showProject={!fixedProject} />)}
          {more && <div ref={end} className="faq-end">{busy ? 'Loading more…' : ''}</div>}
        </div>
      )}
    </div>
  );
}
