// q-gates-dry.mjs — the dry runs of `q gates`: every Stop-time check of a closing reply, and every dispatch check of an Agent
// call, on a draft, each failure printed once with its fix (the gates themselves run: hooks/lib/reply-gates-run.mjs,
// hooks/lib/agent-gates-run.mjs). The questionnaire dry run lives in q-gates.mjs.
//
//   q gates reply --draft <file> [--transcript <file>]   <file> holds the closing reply text; the turn is read from the transcript of
//                                                        the session running in the directory (newest file of its project folder)
//   q gates agent --draft <file.json>                    { "description", "prompt", "model", "subagent_type" }, plus an optional
//                                                        "difficulty" { systems, root, proof, ref, coupling, context } to get its tag;
//                                                        a SKELETON lists the tags each failing check needs (lib/agent-skeleton.mjs)
//
//   replyDraft(file, { cwd, transcript, out, err }) / agentDraft(file, { cwd, transcript, out, err }) -> exit code: 0 pass, 2 refused, 1 unusable input or a call no project could judge

import { existsSync, readFileSync, statSync } from 'node:fs';
import { dirname } from 'node:path';
import { runAgentGates } from '../hooks/lib/agent-gates-run.mjs';
import { TRIAGE_LINE } from '../hooks/lib/block-triage.mjs';
import { assessFields, parseDifficulty, splitReason } from '../hooks/lib/difficulty.mjs';
import { draftStore } from '../hooks/lib/draft-store.mjs';
import { skeletonLines } from '../hooks/lib/agent-skeleton.mjs';
import { TURN_GATES, runReplyGates } from '../hooks/lib/reply-gates-run.mjs';
import { familyOf } from './dispatch-outcomes.mjs';

const REFUSED = 2;
const UNJUDGED = 1;
const NOTE_SHOWN_CHARS = 700;
const TRANSCRIPT_FLAG = '--transcript';

const cleaned = (text) => text.replace(TRIAGE_LINE, '').trim();
const shown = (text) => (text.length > NOTE_SHOWN_CHARS ? `${text.slice(0, NOTE_SHOWN_CHARS)} ...` : text);

// A hook that judges several checks (dispatch-guard) prints one BLOCKED line per failing check.
const failedChecks = (blocks) => blocks.reduce((sum, b) => sum + Math.max(1, (b.text.match(/^BLOCKED:/gm) || []).length), 0);

function refusal(what, blocks) {
  const count = failedChecks(blocks);
  return [
    '',
    `REFUSED: this ${what} fails ${count} check${count === 1 ? '' : 's'}; every one is listed so a single rewrite passes them all.`,
    'Each check is the live hook, run on the draft with what it remembers of this session; the run files, queues and remembers nothing.',
    '',
    blocks.map((b) => `== ${b.gate} ==\n${cleaned(b.text)}`).join('\n\n'),
    '',
  ].join('\n');
}

export const transcriptArg = (args) => {
  const at = args.indexOf(TRANSCRIPT_FLAG);
  return at === -1 ? '' : args[at + 1] || '';
};

function readDraft(file, label, err) {
  try {
    return readFileSync(file, 'utf8');
  } catch (e) {
    err.write(`q gates ${label} --draft: cannot read ${file} (${e.message})\n`);
    return null;
  }
}

const TREE_TAG = /\[tree:\s*([^\]]+?)\s*\]/i;
// An absolute path of this machine: a drive path, or a rooted one. A leading double slash names another host.
const ABSOLUTE_PATH = /(?<![\w.:/\\-])(?:[A-Za-z]:[\\/]|\/(?!\/))[^\s"'`<>|()[\]{},;]+/g;

/** The directory at `path`, or the nearest one above it. */
function directoryOf(path) {
  let at = path;
  while (!(existsSync(at) && statSync(at).isDirectory()) && dirname(at) !== at) at = dirname(at);
  return at;
}

/** The first project a brief names: its `[tree: <root>]`, then each absolute path in order; '' when none is one. */
function namedProject(text) {
  const named = [text.match(TREE_TAG)?.[1], ...(text.match(ABSOLUTE_PATH) || [])].filter(Boolean);
  for (const dir of new Set(named.map(directoryOf))) {
    const store = draftStore(dir);
    if (store.found) return store.root;
  }
  return '';
}

function noteMissingStore(dir, out) {
  if (draftStore(dir).found) return;
  out.write(`NOTE: no project store at ${dir}: each check ran as its live hook does there, so one that needs a project store judged nothing. Run from the project's directory, or add --root <project dir>, to judge a project.\n`);
}

export async function replyDraft(file, { cwd, transcript, out, err }) {
  const reply = readDraft(file, 'reply', err);
  if (reply === null) return 1;
  if (!reply.trim()) {
    err.write('q gates reply --draft: the file holds no reply text\n');
    return 1;
  }
  noteMissingStore(cwd, out);
  const run = await runReplyGates({ reply, cwd, ...(transcript ? { transcript } : {}) });
  out.write(run.transcript
    ? `NOTE: the turn was read from ${run.transcript}; pass ${TRANSCRIPT_FLAG} <file> to judge another session.\n`
    : `NOTE: no session transcript found for ${cwd}: ${TURN_GATES.join(', ')} read the turn and judged nothing. Pass ${TRANSCRIPT_FLAG} <file> to judge them.\n`);
  const warnings = run.notes.map((n) => `${n.gate}: ${shown(cleaned(n.text))}`);
  if (run.blocks.length) {
    out.write(refusal('reply', run.blocks));
    for (const w of warnings) out.write(`WARN ${w}\n`);
    return REFUSED;
  }
  out.write('PASS: every Stop check accepts this reply.\n');
  for (const w of warnings) out.write(`WARN ${w}\n`);
  return 0;
}

const TAG_LINE_PREFIX = '  [difficulty:';
const pasteReadyTag = (lines) => (lines.find((l) => l.startsWith(TAG_LINE_PREFIX)) || '').trim();

function difficultyLines(draft, input) {
  const found = parseDifficulty(input.prompt) || parseDifficulty(input.description);
  const fields = draft.difficulty || found?.fields;
  if (!fields) return [];
  const assessed = assessFields(fields);
  if (!assessed.tag) return [`DIFFICULTY: the six fields do not give a tier yet: ${assessed.problems.join('; ')}.`];
  const lines = [`DIFFICULTY: the scores sum to ${assessed.sum}, which is ${assessed.tier} (family ${assessed.family}). Paste-ready tag:`, `  ${assessed.tag}`];
  if (found && found.tier !== assessed.tier) lines.push(`  The tag in this brief says ${found.tier || '(no tier)'}: replace it with the one above.`);
  const model = typeof input.model === 'string' ? input.model.trim() : '';
  if (model && familyOf(model) !== assessed.family) lines.push(`  The model must be ${assessed.family}, not ${model} (or add [model-override: <reason>]).`);
  const split = splitReason(parseDifficulty(assessed.tag), input.prompt);
  if (split) lines.push(`  Split first: ${split}.`);
  return lines;
}

export async function agentDraft(file, { cwd, transcript, out, err }) {
  const text = readDraft(file, 'agent', err);
  if (text === null) return 1;
  let draft;
  try {
    draft = JSON.parse(text);
  } catch (e) {
    err.write(`q gates agent --draft: cannot read ${file} as JSON (${e.message}). Give { "description": "...", "prompt": "...", "model": "sonnet", "subagent_type": "..." }\n`);
    return 1;
  }
  if (typeof draft?.prompt !== 'string' || !draft.prompt.trim()) {
    err.write('q gates agent --draft: the file holds no "prompt"\n');
    return 1;
  }
  const here = draftStore(cwd).found;
  const elsewhere = here ? '' : namedProject(`${draft.description || ''}\n${draft.prompt}`);
  if (elsewhere) out.write(`NOTE: no project store at ${cwd}: judged as a call made in ${elsewhere}, the project the brief names. Add --root <project dir> to judge another.\n`);
  else noteMissingStore(cwd, out);
  const input = { description: draft.description, prompt: draft.prompt, model: draft.model, subagent_type: draft.subagent_type };
  const run = await runAgentGates({ input, cwd: elsewhere || cwd, ...(transcript ? { transcript } : {}) });
  const guarded = run.blocks.some((b) => b.gate === 'dispatch-guard');
  const blocks = run.blocks.filter((b) => !(guarded && b.gate === 'dispatch-label'));
  const warnings = run.notes.map((n) => `${n.gate}: ${shown(cleaned(n.text))}`);
  const difficulty = difficultyLines(draft, input);
  const skeleton = skeletonLines({ texts: [...blocks, ...run.notes].map((b) => b.text), difficultyTag: pasteReadyTag(difficulty) });
  const judged = here || Boolean(elsewhere);
  if (blocks.length) out.write(refusal('dispatch', blocks));
  else if (judged) out.write('PASS: every dispatch check accepts this call.\n');
  else out.write('NOT JUDGED: the checks that need a project store ran on none, so the live hook may still refuse this call.\n');
  for (const w of warnings) out.write(`WARN ${w}\n`);
  if (difficulty.length) out.write(`${difficulty.join('\n')}\n`);
  if (skeleton.length) out.write(`${skeleton.join('\n')}\n`);
  if (blocks.length) return REFUSED;
  return judged ? 0 : UNJUDGED;
}
