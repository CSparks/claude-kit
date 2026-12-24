// exit-signal — how a check that calls process.exit ends inside the shared shell-check process (KIT-T2257): the call throws this
// signal, which unwinds the check and nothing else. A catch that handles a check's own errors passes the signal on
// (lib/check-fault.mjs does), so no code after the exit runs.
//
//   new ExitSignal(code)      the signal of process.exit(code)
//   isExitSignal(error)       -> true for that signal

export class ExitSignal extends Error {
  constructor(code) {
    super(`the check exited with ${code}`);
    this.name = 'ExitSignal';
    this.code = code;
  }
}

export const isExitSignal = (error) => error instanceof ExitSignal;
