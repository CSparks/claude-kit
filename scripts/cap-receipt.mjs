// cap-receipt.mjs — cap's closing output (KIT-T1040). A caller reads the LAST line of cap's output to
// learn whether anything was written, so that line is always one of:
//   filed <id> … | captured … | resolved …   — the write happened (emitReceipt)
//   cap: refused, nothing was written: <why> — a refusal, exit 1 (refuse)
//   cap: failed, nothing confirmed written: <why> — an unexpected error, exit 1 (installCrashReceipt)
// The receipt prints as soon as the item is written, before the store is scanned for related tickets, so a slow or
// killed scan cannot hide it (KIT-T2171). When the scan adds lines the receipt repeats after them. A ruling demand
// prints as the final line, the receipt directly above it (KIT-T1236).

/** Print the receipt, run `scan` for the hint lines, then the closing lines (the ruling demand); a failed scan is reported. */
export async function emitReceipt(scan, receipt, closingLines = []) {
  console.log(receipt);
  let hints = [];
  try {
    hints = await scan();
  } catch (e) {
    console.error(`cap: the item is written; the scan for related tickets failed: ${e && e.message ? e.message : e}`);
  }
  for (const line of hints) console.log(line);
  if (hints.length) console.log(receipt);
  for (const line of closingLines) console.log(line);
}

/** End the run with a plain refusal line naming why nothing was written. */
export function refuse(reason) {
  console.error(`cap: refused, nothing was written: ${reason}`);
  process.exit(1);
}

/** Turn any uncaught error into a closing failure line instead of a bare stack trace. */
export function installCrashReceipt() {
  process.on('uncaughtException', (e) => {
    console.error(`cap: failed, nothing confirmed written: ${e && e.message ? e.message : e}`);
    process.exit(1);
  });
}
