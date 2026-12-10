// Unit tests for the Overview panel logic.
import test from 'node:test';
import assert from 'node:assert/strict';
import { summarize, overviewPanels, NARROW_ROWS } from './overview.mjs';

test('summary counts open as todo+doing+review; done is not open', () => {
  assert.deepEqual(summarize([{ status: 'todo' }, { status: 'review' }, { status: 'done' }]), { open: 2, review: 1, doing: 0, todo: 1 });
});

test('questions panel keeps open or unseen; mentions panel keeps unread', () => {
  const p = overviewPanels({
    tickets: [],
    priorities: [],
    questions: [{ status: 'open', unseen: false }, { status: 'answered', unseen: true }, { status: 'answered', unseen: false }],
    mentions: [{ unread: true }, { unread: false }],
  });
  assert.equal(p.questions.length, 2);
  assert.equal(p.mentions.length, 1);
});

test('ticket panels split by status and sort by priority', () => {
  const tickets = [
    { id: 'A-T3', status: 'todo', priority: 'low' },
    { id: 'A-T2', status: 'todo', priority: 'high' },
    { id: 'A-T5', status: 'review', priority: 'low' },
    { id: 'A-T4', status: 'review', priority: 'high' },
    { id: 'A-T6', status: 'doing', priority: 'low' },
    { id: 'A-T7', status: 'done', priority: 'high' },
  ];
  const p = overviewPanels({ tickets, priorities: ['high', 'low'], questions: [], mentions: [] });
  assert.deepEqual(p.waiting.map((t) => t.id), ['A-T4', 'A-T5']);
  assert.deepEqual(p.doing.map((t) => t.id), ['A-T6']);
  assert.deepEqual(p.next.map((t) => t.id), ['A-T2', 'A-T3']);
  const shown = [...p.waiting, ...p.doing, ...p.next].map((t) => t.id);
  assert.ok(!shown.includes('A-T7'), 'a done ticket appears in no panel');
});

test('a loading state with no questions, mentions or priorities yields empty panels, not an error', () => {
  const p = overviewPanels({ tickets: [{ id: 'A-T1', status: 'todo', priority: 'low' }] });
  assert.deepEqual(p.next.map((t) => t.id), ['A-T1']);
  assert.deepEqual([p.questions, p.mentions, p.waiting, p.doing], [[], [], [], []]);
});

test('questions and mentions keep server order', () => {
  const p = overviewPanels({
    tickets: [],
    priorities: [],
    questions: [{ id: 'q2', status: 'open' }, { id: 'q1', status: 'open' }],
    mentions: [{ id: 'm2', unread: true }, { id: 'm1', unread: true }],
  });
  assert.deepEqual(p.questions.map((q) => q.id), ['q2', 'q1']);
  assert.deepEqual(p.mentions.map((m) => m.id), ['m2', 'm1']);
});

test('narrow screens show 8 rows for the lead panel and 4 for the others', () => assert.deepEqual(NARROW_ROWS, { lead: 8, other: 4 }));
