// What the JavaScript answers for the inputs compare_pure.rs passes in, and what it reads back from the files the Rust
// wrote. Usage: node compare_pure.mjs <kit root> <input json file>   (prints one JSON object)

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const [kit, inputFile] = process.argv.slice(2);
const load = (rel) => import(pathToFileURL(join(kit, rel)).href);
const input = JSON.parse(readFileSync(inputFile, 'utf8'));
process.env.CLAUDE_KIT_BUILD_SLOT_DIR = input.slots;
process.env.CLAUDE_KIT_TURN_STATE = input.turns;

const { FAMILIES } = await load('scripts/code-graph-families.mjs');
const broken = await load('hooks/lib/broken-crates.mjs');
const checks = await load('hooks/lib/crate-checks.mjs');
const docs = await load('scripts/doc-tree.mjs');
const { listOf, crateFolderViolation } = await load('hooks/lib/crate-folder-gate.mjs');
const { storeWriteViolation } = await load('hooks/lib/store-write-gate.mjs');
const { isUnreachableSource } = await load('hooks/lib/unreachable-source.mjs');
const { messageFileProblem } = await load('hooks/legacy/lib/message-file-owner.mjs');

const slash = (p) => String(p).replace(/\\/g, '/');
const first = (line) => (re) => line.match(re)?.[1];

const out = {
  families: input.lines.map((line) => FAMILIES.map((f) => ({
    imports: f.imports.map(first(line)).filter((v) => v !== undefined),
    defs: f.defs.map(([re, kind]) => [first(line)(re), kind]).filter(([v]) => v !== undefined),
  }))),
  outputs: input.outputs.map((text) => ({
    firstError: broken.firstError(text),
    failed: checks.outcomeOf(text).failed,
    compileFailed: checks.outcomeOf(text, { compileOnly: true }).failed,
    killed: checks.wasKilled(text),
    locked: checks.wasLinkLocked(text),
  })),
  commands: input.commands.map((command) => ({
    compiles: checks.cargoCompiles(command).map((c) => [c.args, c.compileOnly, c.at]),
    covers: checks.exitCoversEveryCompile(command),
    piped: checks.exitCoversEveryCompile(command, { pipefail: true }),
  })),
  purposes: input.markdown.map((text) => docs.purposeOf(text)),
  links: input.markdown.map((text) => docs.docLinkTargets('a/b/README.md', text)),
  index: docs.buildIndex(input.docRoot),
  orphans: docs.orphanDocs(input.docRoot),
  lists: input.manifests.map((text) => [listOf(text, 'members'), listOf(text, 'exclude')]),
  folders: input.newFiles.map((file) => {
    const v = crateFolderViolation(file, { exists: false });
    return v ? [slash(v.dir), v.rel, v.member] : null;
  }),
  store: input.storeFiles.flatMap((file) => input.edits.map((toolInput) => {
    const v = storeWriteViolation(file, { exists: existsSync(file), toolInput });
    return v ? [v.rel, v.command, v.why, v.exact ?? null] : null;
  })),
  unreachable: input.sources.map((file) => isUnreachableSource(file)),
  markers: broken.readBroken(input.now),
  checks: checks.readChecks(input.tree),
  message: messageFileProblem(input.message, 's|other', 'FOOTER'),
};
process.stdout.write(JSON.stringify(out));
