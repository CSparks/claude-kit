// The live question counts (open, unseen) behind the nav badge, the start page and the Questions page. All users share ONE
// server-sent stream: the server sends the counts on connect and whenever any session records a question or an answer.
// A stream that cannot connect leaves the counts empty and the pages still load their own data.

import { useEffect, useState } from 'react';
import { watchQuestionCounts } from '../services/api';
import type { QuestionCounts } from '../types';

type Listener = (counts: QuestionCounts) => void;

const listeners = new Set<Listener>();
let latest: QuestionCounts | null = null;
let closeStream: (() => void) | null = null;

function subscribe(listener: Listener): () => void {
  listeners.add(listener);
  if (latest) listener(latest);
  if (!closeStream) {
    closeStream = watchQuestionCounts((counts) => {
      latest = counts;
      listeners.forEach((l) => l(counts));
    });
  }
  return () => {
    listeners.delete(listener);
    if (!listeners.size && closeStream) {
      closeStream();
      closeStream = null;
    }
  };
}

export function useQuestionCounts(): QuestionCounts | null {
  const [counts, setCounts] = useState<QuestionCounts | null>(latest);
  useEffect(() => subscribe(setCounts), []);
  return counts;
}
