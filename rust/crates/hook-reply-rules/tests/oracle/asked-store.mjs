// What the JavaScript reads from the question store the Rust wrote (argv[2]), then what it writes into a second store
// (argv[3]) for the Rust to read.
import * as store from '../../../../../hooks/lib/asked-store.mjs';

const [dir, theirs] = [process.argv[2], process.argv[3]];
const NOW = Date.parse('2026-12-08T08:00:00.000Z');
const refused = (run) => { try { run(); return ''; } catch (e) { return e.message; } };
const read = (from) => ({
  state: store.readState(from),
  counts: store.questionCounts(from),
  summary: store.summaryLine(from),
  unannounced: store.unannounced(from, { session: 's1', project: 'p', now: NOW }).map((r) => r.id),
  open: store.openFor(from, 's3').map((r) => r.id),
});

const mine = read(dir);
const [first] = mine.state.records;
const errors = [
  refused(() => store.answerQuestion(dir, first.id, { text: '  ' })),
  refused(() => store.answerQuestion(dir, first.id, { text: 'x'.repeat(2000) })),
  refused(() => store.answerQuestion(dir, 'qa-nope', { text: 'x' })),
  refused(() => store.answerQuestion(dir, 'qa-', { text: 'x' })),
];
const added = store.addQuestion(theirs, { project: 'p', session: 's1', words: 'Why  is IT slow?', message: 'Why  is IT slow? Tell me.', at: '2026-12-08T07:00:00.000Z' });
store.answerQuestion(theirs, added.id, { text: 'The disk.', session: 's1', at: '2026-12-08T07:05:00.000Z' });
store.writeConfig(theirs, { notify: true });

process.stdout.write(JSON.stringify({ ...mine, errors, written: read(theirs) }));
