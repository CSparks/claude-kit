// merge — one hook answer from the results of several checks of one call (KIT-T2257). The harness reads one exit status, one stdout
// and one stderr per hooks.json line; every text a check's own line would have put before the model or the maintainer is kept.
//
//   mergeResults(rows, input) -> { status, stdout, stderr }
//     rows: [{ script, rider?, status, stdout, stderr, error? }] in the order their texts are printed; input: the call's tool_input
//
// Any refusal (status 2): status 2, stderr holds every refusal in order, then the context the other checks gave, because the harness
// ignores stdout of a refusal; stdout keeps the rest for the transcript. No refusal: the JSON outputs become one object, contexts
// and user messages joined in order, and each input field a check changed is changed once. A check that failed any other way
// (status 1, a signal) makes the status its own only when no JSON would be lost with it.

const REFUSED = 2;
const CRASHED = 1;

function documentOf(text) {
  try {
    const value = JSON.parse(text);
    return value && typeof value === 'object' && !Array.isArray(value) ? value : null;
  } catch {
    return null;
  }
}

const endLine = (text) => (text.endsWith('\n') ? text : `${text}\n`);
const sameValue = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Several texts one after another, each on its own lines; one text alone is unchanged. */
function joinTexts(texts) {
  const present = texts.map((t) => String(t || '')).filter((t) => t.trim());
  return present.map((text, i) => (i < present.length - 1 ? endLine(text) : text)).join('');
}

const joined = (values) => values.filter(Boolean).join('\n');

function changedInput(outputs, input) {
  const updates = outputs.map((o) => o.updatedInput).filter(Boolean);
  if (!updates.length) return {};
  const changes = updates.map((update) => Object.fromEntries(Object.entries(update).filter(([key, value]) => !sameValue(value, input[key]))));
  return { updatedInput: Object.assign({}, input, ...changes) };
}

function joinDocuments(documents, input) {
  const outputs = documents.map((d) => d.hookSpecificOutput).filter(Boolean);
  const merged = Object.assign({}, ...documents);
  const systemMessage = joined(documents.map((d) => d.systemMessage));
  if (systemMessage) merged.systemMessage = systemMessage;
  if (outputs.length) {
    const additionalContext = joined(outputs.map((o) => o.additionalContext));
    merged.hookSpecificOutput = Object.assign({}, ...outputs, changedInput(outputs, input), additionalContext ? { additionalContext } : {});
  }
  return JSON.stringify(merged);
}

function contextFor(row) {
  const document = documentOf(row.stdout);
  if (document) return joined([document.systemMessage, document.hookSpecificOutput?.additionalContext]);
  return row.rider ? String(row.stdout || '').trim() : '';
}

const crashTexts = (row) => joinTexts([row.stderr, row.error?.message]);

export function mergeResults(rows, input = {}) {
  const refused = rows.filter((r) => r.status === REFUSED);
  const passed = rows.filter((r) => r.status === 0);
  const crashed = rows.filter((r) => r.status !== REFUSED && r.status !== 0);
  if (refused.length) {
    return {
      status: REFUSED,
      stderr: joinTexts([...refused.map((r) => r.stderr), ...passed.map(contextFor)]),
      stdout: joinTexts([...passed.flatMap((r) => [r.stderr, documentOf(r.stdout) ? '' : r.stdout]), ...crashed.map(crashTexts)]),
    };
  }
  const answers = passed.filter((r) => documentOf(r.stdout));
  const plain = joinTexts([...passed.filter((r) => !answers.includes(r)), ...crashed].map((r) => r.stdout));
  const said = rows.map((r) => (crashed.includes(r) ? crashTexts(r) : r.stderr));
  if (!answers.length) return { status: crashed.length ? crashed[0].status ?? CRASHED : 0, stdout: plain, stderr: joinTexts(said) };
  const stdout = answers.length === 1 ? answers[0].stdout : joinDocuments(answers.map((r) => documentOf(r.stdout)), input);
  return { status: 0, stdout, stderr: joinTexts([...said, plain]) };
}
