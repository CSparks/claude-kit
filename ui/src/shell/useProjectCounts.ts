// Per-project counts for the chrome: open questions (by project folder name) and unread mentions (by project key).
// Two requests serve every project: the questions answer lists each project's open count, the mentions answer each
// project's unread count. Both reload on a mention ack, on window focus and when the live question counts change.
// Best-effort: a failed request reads as 0.

import { useCallback } from 'react';
import { getMentions, getQuestions, MENTIONS_CHANGED_EVENT } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { useQuestionCounts } from '../lib/useQuestionCounts';
import { useReloadOn } from '../lib/useReloadOn';

const RELOAD_EVENTS = [MENTIONS_CHANGED_EVENT, 'focus'] as const;
const PAGE_SIZE = 10;

export interface ProjectCounts {
  questionsOpen(folder: string): number;
  mentionsUnread(key: string): number;
}

export function useProjectCounts(): ProjectCounts {
  const live = useQuestionCounts();
  const questions = useAsync(() => getQuestions({ pageSize: PAGE_SIZE }), [live?.open, live?.total]);
  const mentions = useAsync(() => getMentions(), []);
  const reloadQuestions = questions.reload;
  const reloadMentions = mentions.reload;
  const reload = useCallback(() => { reloadQuestions(); reloadMentions(); }, [reloadQuestions, reloadMentions]);
  useReloadOn(reload, RELOAD_EVENTS);

  const openByFolder = questions.data?.projects;
  const unreadByKey = mentions.data?.projects;
  return {
    questionsOpen: (folder) => openByFolder?.find((p) => p.name === folder)?.open ?? 0,
    mentionsUnread: (key) => unreadByKey?.find((p) => p.key === key)?.unread ?? 0,
  };
}
