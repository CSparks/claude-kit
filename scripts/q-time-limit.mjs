// q-time-limit.mjs — the time limits a q call keeps, so it ends with a message instead of hanging (KIT-T2064).
// No imports: the thin client (q-client.mjs) loads it before anything else.
//
//   queryBudgetMs()          -> how long `q code` may spend refreshing, loading and matching (CLAUDE_KIT_Q_BUDGET_MS)
//   serverWaitMs()           -> how long the client waits for the resident server (CLAUDE_KIT_Q_SERVER_WAIT_MS)
//   handBackMs()             -> how long the resident server matches one search before the caller must run it (CLAUDE_KIT_Q_HAND_BACK_MS)
//   HUNG_MS                  -> how long the resident server may work on one request before it ends itself
//   stoppedRow(read, total, at) -> the answer row a search cut short by the query limit carries
//   busyRow(dbPath)          -> the answer row when another writer held the index, so it was searched as it stood
//   serverWaitNote(ms)       -> the stderr line when the client leaves a server that has not answered

export const QUERY_BUDGET_MS = 60_000;
// The resident server answers one query at a time for every session on the machine; past this wait the
// caller answers in-process instead of queueing behind the others.
export const SERVER_WAIT_MS = 20_000;
const HAND_BACK_MS = 3_000;
export const HUNG_MS = 5 * 60_000;
const MS_PER_SECOND = 1000;

const fromEnv = (name, fallback) => {
  const raw = process.env[name];
  const value = raw === undefined || raw === '' ? NaN : Number(raw);
  return Number.isFinite(value) && value >= 0 ? value : fallback;
};

export const queryBudgetMs = () => fromEnv('CLAUDE_KIT_Q_BUDGET_MS', QUERY_BUDGET_MS);
export const handBackMs = () => fromEnv('CLAUDE_KIT_Q_HAND_BACK_MS', HAND_BACK_MS);
export const serverWaitMs =() => fromEnv('CLAUDE_KIT_Q_SERVER_WAIT_MS', SERVER_WAIT_MS);

const seconds = (ms) => `${ms / MS_PER_SECOND} s`;

// `stopped` marks the row for codeVerbRows, which then adds no "No hits" advice and drops the marker.
// `at` is the file the pattern was still matching in: there the pattern itself is the cost.
export const stoppedRow = (read, total, at = null) => ({
  loc: '',
  stopped: true,
  text: `STOPPED at the ${seconds(queryBudgetMs())} query limit after ${read} of ${total} candidate files${at ? ` (still matching in ${at})` : ''}: the hits below are partial and a missing hit proves nothing; narrow with --path, --lang or a longer literal, and never nest repeats such as (x.*\\n)* : with -U a . also matches a newline`,
});

// A partial answer like `stoppedRow`: the index could not be brought up to date, so a missing hit proves nothing.
export const busyRow = (dbPath) => ({
  loc: '',
  stopped: true,
  text: `NOTE: the index ${dbPath} is being written by another q (the resident server or another session), so this answer comes from it as last refreshed: edits since then may be missing and a missing hit proves nothing`,
});

export const serverWaitNote =(ms) => `q: no answer from the q server in ${seconds(ms)} (it answers one query at a time for every session on this machine); answering here instead`;
