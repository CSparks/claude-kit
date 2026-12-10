// Lazy loading for the Questions feed: the first page comes from useQuestionsData; this hook fetches the pages after it as the
// reader nears the end, and starts over whenever the first page or the filter changes.

import { useCallback, useEffect, useRef, useState } from 'react';
import { getQuestions } from '../../services/api';
import type { Question, QuestionsView } from '../../types';

interface Filter { project: string; status: string; q: string; pageSize: number }

export function useMoreQuestions(first: QuestionsView | null | undefined, filter: Filter) {
  const [extra, setExtra] = useState<Question[]>([]);
  const [next, setNext] = useState(2);
  const [busy, setBusy] = useState(false);
  const running = useRef(false);

  useEffect(() => { setExtra([]); setNext(2); }, [first, filter.project, filter.status, filter.q, filter.pageSize]);

  const pages = first?.pages ?? 1;
  const more = next <= pages;
  const loadMore = useCallback(() => {
    if (!more || running.current) return;
    running.current = true;
    setBusy(true);
    getQuestions({ ...filter, page: next })
      .then((view) => { setExtra((old) => [...old, ...view.records]); setNext((n) => n + 1); })
      .catch(() => undefined)
      .finally(() => { running.current = false; setBusy(false); });
  }, [more, next, filter]);

  return { extra, more, busy, loadMore };
}
