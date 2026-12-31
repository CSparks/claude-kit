// clean-guard.mjs — the cargo commands this runner carries out (KIT-T2222, KIT-T2574). `cargo clean` deletes programs other
// writers may be running, and which folder and whose only the Rust runner tells (rust/crates/kit-build/src/clean_guard.rs).
//
//   lineRefusal(args) -> '' when the first word behind a `+toolchain` is in the table, else the text of the refusal
// No alias can take a name of the table: cargo reads its own commands first. It can take clippy, fmt, nextest and the one-letter
// names, so those are not in it.

export const CARRIED_OUT = new Set(['build', 'check', 'test', 'run', 'doc', 'bench', 'rustc', 'metadata', 'tree', 'fetch', 'update', 'generate-lockfile', '--version']);

export function lineRefusal(args) {
  const word = args[args[0]?.startsWith('+') ? 1 : 0];
  if (CARRIED_OUT.has(word)) return '';
  return [
    `[clean-guard] refused: this build runner carries out only cargo ${[...CARRIED_OUT].join(', ')}, with nothing but +<toolchain> ahead.`,
    'Any other line may be a clean, which deletes programs other writers may be running. Use the Rust runner (bin/kit-build).',
    'Write options behind the command and an alias or a one-letter name in full; clippy, fmt and nextest by their own programs,',
    '`cargo-clippy clippy`, `cargo-fmt fmt` and `cargo-nextest nextest`.',
    'error: [clean-guard] NOT RUN: nothing was built or deleted.',
  ].join('\n');
}
