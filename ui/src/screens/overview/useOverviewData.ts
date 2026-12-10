// The records behind one project's Overview: its tickets, its questions (asked under the project's folder name) and its
// mentions. They load together and reload on mount, window focus and a project change. `loading` and `error` describe only
// the first answer, so a reload never blanks the screen.

import { useMemo } from 'react';
import { getMentions, getQuestions, getTickets, PROJECTS_CHANGED_EVENT } from '../../services/api';
import { useAsync } from '../../lib/useAsync';
import { useReloadOn } from '../../lib/useReloadOn';
import type { Mention, Question, TicketListItem } from '../../types';

const RELOAD_EVENTS = ['focus', PROJECTS_CHANGED_EVENT] as const;
const QUESTION_PAGE_SIZE = 100;

interface OverviewData {
  tickets: TicketListItem[];
  questions: Question[];
  mentions: Mention[];
}

const NONE: OverviewData = { tickets: [], questions: [], mentions: [] };

async function load(key: string, folder: string): Promise<OverviewData> {
  const [tickets, questions, mentions] = await Promise.all([
    getTickets(key),
    getQuestions({ project: folder, pageSize: QUESTION_PAGE_SIZE }),
    getMentions({ project: key }),
  ]);
  // A server that ignores the project filter answers every project's mentions.
  return { tickets, questions: questions.records, mentions: mentions.mentions.filter((m) => m.projectKey === key) };
}

export function useOverviewData(key: string, folder: string) {
  const { data, loading, error, reload } = useAsync(() => load(key, folder), [key, folder]);
  useReloadOn(reload, RELOAD_EVENTS);
  return useMemo(() => ({ ...(data ?? NONE), loading: loading && !data, error: data ? null : error, reload }), [data, loading, error, reload]);
}
