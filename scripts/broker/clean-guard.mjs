// clean-guard.mjs — this runner deletes nothing: every `cargo clean` it is asked for is refused (KIT-T2222, KIT-T2574). Which
// folder a clean deletes, and who uses it, only the Rust runner tells (rust/crates/kit-build/src/clean_guard.rs).
//
//   cleanRefusal({ args, sub, gated, typed, env }) -> '' for a line that is no clean, else the text of the refusal
//     sub, gated   from classify; `typed` the subcommand as written
// A line that may be a clean in a form classify does not read is refused too: another folder named by -C, a dotted alias, an
// alias from the environment, and the word itself behind anything unread. Not seen: an alias in the cargo home's own config.

const refusal = [
  '[clean-guard] refused: cargo clean deletes built programs other writers may be running, and this build runner cannot tell who does.',
  'Run it where the kit has its Rust runner (bin/kit-build). For a build timing, set a private CARGO_TARGET_DIR outside the',
  'checkout: a new empty folder is a cold build and needs no clean.',
  'error: [clean-guard] NOT CLEANED: nothing was deleted.',
].join('\n');

export function cleanRefusal({ args, sub, gated, typed, env = process.env }) {
  const own = args.includes('--') ? args.slice(0, args.indexOf('--')) : args;
  const first = own.find((word) => !word.startsWith('+')) || '';
  const isUnread = own.some((word) => /^-[A-Za-z]*C/.test(word)) || typed.includes('.')
    || (args.includes('clean') && (!gated || first.startsWith('-')))
    || Object.entries(env).some(([name, words]) => /^CARGO_ALIAS_/i.test(name) && /\bclean\b/.test(words));
  return sub === 'clean' || isUnread ? refusal : '';
}
