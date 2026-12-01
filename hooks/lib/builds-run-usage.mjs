// builds-run-usage.mjs — the one wording of a `builds --run` call's form, shared by the gate's refusal (source-shell-advice)
// and the launcher's own usage error (scripts/broker/detached-run.mjs).
//
//   LAUNCHER_USAGE    the form with placeholders
//   LAUNCHER_EXAMPLE  one call that passes: a cd and a filter inside the quotes, --out under the directory's target/
//   LAUNCHER_NOTES    the wrong turns agents make, one line each
//   BUILDS_HELP       every form of `builds`, one line each: what `builds --help` prints
//   RUN_LIMIT_S       the run's kill limit: DEFAULT, and MAX for an override that names its reason (`--limit N --why "<reason>"`,
//                     KIT-T1377); the gate and the launcher both refuse a raise with no reason or past MAX

export const RUN_LIMIT_S = { DEFAULT: 1200, MAX: 7200 };
export const LAUNCHER_USAGE = 'builds --run "<command>" --out <file> --timeout N --tool-timeout N';
export const LAUNCHER_EXAMPLE = 'builds --run "cd crates/foo && cargo test -p foo 2>&1 | tail -30" --out crates/foo/target/test.txt --timeout 170 --tool-timeout 180';
export const LAUNCHER_NOTES = [
  '--out is target/<file> relative to the directory you run in, or a file under the session scratchpad.',
  'A cd, a pipe and a redirect go INSIDE the quoted command; nothing follows the call. When it ends, read the --out file.',
  `A run is stopped after ${RUN_LIMIT_S.DEFAULT} s. A run known to be longer (a full suite the maintainer approved) adds --limit N --why "<reason>", N at most ${RUN_LIMIT_S.MAX}; the reason is recorded on the run, in finished.log and in builds --result.`,
];

// Every form of `builds`, printed by `builds --help` (KIT-T1687): a launcher probed with no command is refused by the gate.
export const BUILDS_HELP = [
  'builds                         who is building on this machine: the budget, each hold, each waiter, broken crates',
  `${LAUNCHER_USAGE}`,
  '                               run a long command once in a process that outlives your turn; it waits once inside the call',
  'builds --result <run id>       one read of a run: still running, or how it ended and the tail of its output',
  'builds --wait "<file>"         one wait until no build compiles that file (the call a refused edit names)',
  'builds --broken                the crates that do not compile, since when, last edited by whom',
  'builds --audit                 the readout plus project settings asking for more cores than the budget',
  `example: ${LAUNCHER_EXAMPLE}`,
  ...LAUNCHER_NOTES,
  'A run\'s end is one line in target/broker/finished.log: read one run with builds --result <id>, never tail the log.',
];
