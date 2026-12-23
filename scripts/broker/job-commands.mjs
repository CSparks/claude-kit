// job-commands.mjs — what a job runs and how its run is judged.
//
// `jobCommands(cfg, job)` → the job's commands, or `verify_default` when it gave none; a job marked `exactCommands` (a
//   landing gate chose its list) keeps that list even when it is empty.
// `isGreen(entries)` → every command exited 0 or failed only on foreign tests or known-red compile errors.
// `foreignOf(entries)` → the foreign failures across the commands.
// `abortOf(entries)` → the first `aborted` ({ kind: 'cancel'|'timeout', message }) the daemon put on a command, or null.
// `landedJob(job)` → what a landing commit records of its job for a resumed landing (resume.mjs).

export const jobCommands = (cfg, job) => (Array.isArray(job.commands) && (job.commands.length || job.exactCommands) ? job.commands : cfg.verifyDefault);

export const isGreen = (entries) => entries.every((c) => c.exit === 0 || (c.foreign && c.foreign.length) || (c.knownRed && c.knownRed.clean));

export const foreignOf = (entries) => entries.flatMap((c) => c.foreign || []);

export const landedJob = (job) => ({ id: job.id, ticket: job.ticket || null, title: job.title || null, noPin: !!job.noPin });

export const abortOf = (entries) => (entries.find((c) => c.aborted) || {}).aborted || null;
