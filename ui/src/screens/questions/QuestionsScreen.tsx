// The Questions screen, one component for two places: a project tab fixes the project (`fixedProject`; every request sends its
// folder name and there is no project control) and the top bar page leaves it free. Wide: the list on the left and the chosen
// thread on the right (the first row when none is chosen); narrow: the thread opens under the chosen row. Search, status, page,
// size and the chosen row live in the address; the rows per page are remembered in the browser. A question recorded while the
// screen is open shows as "N new" to click and never moves the page.

import { useSearchParams } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { Pager } from '../../components/Pager';
import { QuestionFilters } from './QuestionFilters';
import { QuestionList } from './QuestionList';
import { QuestionThread } from './QuestionThread';
import { useQuestionsData } from './useQuestionsData';
import './Questions.css';

const PAGE_SIZES = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE = 25;
const SIZE_KEY = 'kit:questions-page-size';

export interface FixedProject {
  name: string;
  label: string;
}

function savedSize(): number {
  const size = Number(localStorage.getItem(SIZE_KEY));
  return PAGE_SIZES.includes(size) ? size : DEFAULT_PAGE_SIZE;
}

export function QuestionsScreen({ fixedProject }: { fixedProject?: FixedProject }) {
  const [params, setParams] = useSearchParams();
  const project = fixedProject ? fixedProject.name : params.get('project') ?? '';
  const status = params.get('status') ?? '';
  const search = params.get('q') ?? '';
  const sel = params.get('sel') ?? '';
  const page = Math.max(1, Number(params.get('page')) || 1);
  const pageSize = PAGE_SIZES.includes(Number(params.get('size'))) ? Number(params.get('size')) : savedSize();
  const { data, loading, error, reload, arrived } = useQuestionsData({ project, status, q: search, page, pageSize });

  const change = (next: Record<string, string>) => setParams((old) => {
    const merged = new URLSearchParams(old);
    for (const [key, value] of Object.entries(next)) (value ? merged.set(key, value) : merged.delete(key));
    return merged;
  }, { replace: true });
  const setSize = (size: number) => { localStorage.setItem(SIZE_KEY, String(size)); change({ size: String(size), page: '' }); };
  const showNew = () => { change({ page: '' }); reload(); };

  const records = data?.records ?? [];
  const chosen = records.find((r) => r.id === sel) ?? null;
  const pager = data && (
    <Pager page={data.page} pages={data.pages} total={data.total} pageSize={data.pageSize} sizes={PAGE_SIZES} onPage={(next) => change({ page: next > 1 ? String(next) : '' })} onSize={setSize} />
  );

  return (
    <div className="qs">
      <QuestionFilters search={search} status={status} project={project} projects={data?.projects ?? []} projectFree={!fixedProject} onChange={change} />
      {arrived > 0 && <button className="btn btn-primary questions-new" onClick={showNew}>{arrived} new, show them</button>}
      {error && !data && <ErrorState message={error} onRetry={reload} />}
      {loading && !data && <Loading label="Loading your questions…" />}
      {data && (
        <div className="qm">
          <QuestionList records={records} total={data.total} selectedId={chosen?.id ?? ''} needle={search} showProject={!fixedProject} onSelect={(id) => change({ sel: id })} pager={pager} />
          <QuestionThread question={chosen ?? records[0] ?? null} needle={search} showProject={!fixedProject} />
        </div>
      )}
    </div>
  );
}
