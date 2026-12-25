// check-fault-file — files the kit tickets of a hook's thrown checks, in its own process so the hook can file at exit
// (lib/check-fault.mjs). Reads an array of fileKitBug arguments as JSON on stdin and prints one ticket id per line. Ends
// with status 1 when its input has not come to an end in time.

import { fileKitBug } from '../../scripts/kit-bug.mjs';

const INPUT_LIMIT_MS = 3000;

const late = setTimeout(() => process.exit(1), INPUT_LIMIT_MS);
const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
clearTimeout(late);
for (const ticket of JSON.parse(Buffer.concat(chunks).toString('utf8'))) process.stdout.write(`${fileKitBug(ticket)?.id || ''}\n`);
