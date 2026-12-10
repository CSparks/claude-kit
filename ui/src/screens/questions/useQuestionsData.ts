// The page of questions the screen shows, kept live. `arrived` counts questions recorded since the page loaded; they never move
// the page, the screen offers them as "N new" and `showNew` reloads. A change in the open / answered / unseen / dismissed counts
// with nothing new arrived (an answer, a seen mark) reloads by itself. Answers on screen count as seen, on disk, after a dwell.

import { useEffect } from 'react';
import { getQuestions, markQuestionsSeen } from '../../services/api';
import { useAsync } from '../../lib/useAsync';
import { useQuestionCounts } from '../../lib/useQuestionCounts';
import type { Question, QuestionCounts } from '../../types';

const SEEN_DWELL_MS = 8000;

export interface QuestionsQuery {
  project: string;
  status: string;
  q: string;
  page: number;
  pageSize: number;
}

const shapeOf = (c: QuestionCounts) => `${c.open}:${c.answered}:${c.unseen}:${c.dismissed}`;
const newestAnswerAt = (q: Question) => q.answers[q.answers.length - 1]?.at ?? '';

export function useQuestionsData({ project, status, q, page, pageSize }: QuestionsQuery) {
  const counts = useQuestionCounts();
  const { data, loading, error, reload } = useAsync(
    () => getQuestions({ project, status, q, page, pageSize }),
    [project, status, q, page, pageSize],
  );

  const arrived = data && counts ? counts.total - data.counts.total : 0;
  const shape = counts ? shapeOf(counts) : '';
  const loadedShape = data ? shapeOf(data.counts) : '';
  useEffect(() => { if (data && shape && arrived <= 0 && shape !== loadedShape) reload(); }, [shape, loadedShape, arrived, data, reload]);

  const upTo = (data?.records ?? []).filter((r) => r.unseen).map(newestAnswerAt).sort().pop() ?? '';
  useEffect(() => {
    if (!upTo) return undefined;
    const timer = setTimeout(() => { if (document.visibilityState === 'visible') void markQuestionsSeen(upTo).catch(() => undefined); }, SEEN_DWELL_MS);
    return () => clearTimeout(timer);
  }, [upTo]);

  return { data, loading, error, reload, arrived: Math.max(0, arrived) };
}
