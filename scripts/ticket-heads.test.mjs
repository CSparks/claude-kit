import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ticketHeads } from './ticket-heads.mjs';

const root = mkdtempSync(join(tmpdir(), 'ticket-heads-'));
process.env.CLAUDE_KIT_CACHE_DIR = join(root, 'cache');

const ticket = join(root, 'T-T001-a.md');
const write = (status) => writeFileSync(ticket, `---\r\nid: T-T001\r\nstatus: ${status}\r\n---\r\nbody\r\n`);
const heads = () => ticketHeads(root).map((h) => [h.name, h.fm]).sort(([a], [b]) => (a < b ? -1 : 1));

try {
  write('todo');
  writeFileSync(join(root, 'INDEX.md'), 'board\n');
  writeFileSync(join(root, 'bare.md'), 'no block\n');
  const first = heads();
  assert.deepEqual(first, [['T-T001-a.md', 'id: T-T001\r\nstatus: todo'], ['bare.md', null]]);

  // Same time and size: the file is not opened again.
  const { atime, mtime } = statSync(ticket);
  utimesSync(ticket, atime, mtime);
  const stamp = statSync(ticket).mtimeMs;
  heads();
  write('done');
  utimesSync(ticket, atime, mtime);
  assert.equal(statSync(ticket).mtimeMs, stamp);
  assert.equal(heads()[0][1], 'id: T-T001\r\nstatus: todo');

  write('review');
  assert.equal(heads()[0][1], 'id: T-T001\r\nstatus: review');
  assert.deepEqual(ticketHeads(join(root, 'none')), []);
  console.log('ticket-heads: 4 passed');
} finally {
  rmSync(root, { recursive: true, force: true });
}
