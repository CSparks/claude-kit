// store-prose-route — the way past a refusal of a line that hands prose to a kit store verb (KIT-T2179, KIT-T1618).
//
//   storeProseRoute(command) -> '' for a line that names no store verb; else the forms the gate reads as data.
//
// The gate takes quoted prose as data only from the bare verb. A script path (`node scripts/t.mjs`) is read as any other
// script, since a project file may share the name.

const STORE_CALL = /(?:^|[;&|\n]\s*)(?:(?:t|cap)|node\s+[^\s;&|]*\b(?:t|cap)\.mjs["']?)\s+\S/;

export const STORE_PROSE_ROUTE = 'For a kit store call: type the bare verb (t, cap), not a script path, as a call of its own with the text in single quotes. '
  + 'Or write the text to a scratch file with the Write tool and pass it: t notes <id> --file <path> (also t comment <id> --file <path>, cap <type> --file <path>).';

export const storeProseRoute = (command) => (STORE_CALL.test(String(command)) ? STORE_PROSE_ROUTE : '');
