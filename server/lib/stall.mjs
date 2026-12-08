// stall — a test lever: blocks the process for `ms` on every request of the routes it guards, the way a slow synchronous scan of
// the project stores does (KIT_SLOW_STALL_MS). The fault tests use it to prove that slow work never holds up the questions.
//
//   stall(ms) -> Express middleware

export function stall(ms) {
  const gate = new Int32Array(new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT));
  return (req, res, next) => {
    Atomics.wait(gate, 0, 0, ms);
    next();
  };
}
