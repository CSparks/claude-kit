// Overview panel logic: the ticket counts and which records each panel shows.
import { sortCards } from './lanes.mjs';

export const NARROW_ROWS = { lead: 8, other: 4 };

export function summarize(tickets) {
  const count = (status) => tickets.filter((t) => t.status === status).length;
  const todo = count('todo');
  const doing = count('doing');
  const review = count('review');
  return { open: todo + doing + review, review, doing, todo };
}

export function overviewPanels({ tickets = [], priorities = [], questions = [], mentions = [] }) {
  const lane = (status) => sortCards(tickets.filter((t) => t.status === status), priorities);
  return {
    waiting: lane('review'),
    questions: questions.filter((q) => q.status === 'open' || q.unseen),
    mentions: mentions.filter((m) => m.unread),
    doing: lane('doing'),
    next: lane('todo'),
  };
}
