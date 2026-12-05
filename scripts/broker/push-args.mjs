// push-args.mjs — read the arguments of one `git push` (KIT-T1766).
//
//   parsePushArgs(argv) -> { dirs, remote, refspecs } | null
//     argv is everything after `git`: global options (-C <dir>, -c <k=v>), `push`, push options, remote, refspecs.
//     `dirs` are the -C directories in order. null = not a push, or a push whose pre-push hook sees more than one plain
//     branch update (--all, --mirror, --tags, --prune, --delete, --dry-run, --no-verify): the caller leaves it alone.

const OPTIONS_WITH_VALUE = new Set(['-o', '--push-option', '--repo', '--receive-pack', '--exec']);
const LEFT_ALONE = new Set(['--no-verify', '--dry-run', '--delete', '--all', '--mirror', '--tags', '--prune']);
const LEFT_ALONE_SHORT = /[nd]/;

function leadingOptions(argv) {
  const dirs = [];
  let i = 0;
  for (; i < argv.length && argv[i] !== 'push'; i++) {
    if (argv[i] === '-C') dirs.push(argv[++i] ?? '.');
    else if (argv[i] === '-c') i++;
    else if (!argv[i].startsWith('-')) return null;
  }
  return i < argv.length ? { dirs, rest: argv.slice(i + 1) } : null;
}

export function parsePushArgs(argv) {
  const head = leadingOptions(argv);
  if (!head) return null;
  const positional = [];
  for (let i = 0; i < head.rest.length; i++) {
    const a = head.rest[i];
    if (LEFT_ALONE.has(a) || (/^-[A-Za-z]+$/.test(a) && LEFT_ALONE_SHORT.test(a))) return null;
    if (OPTIONS_WITH_VALUE.has(a)) i++;
    else if (!a.startsWith('-')) positional.push(a);
  }
  return { dirs: head.dirs, remote: positional[0] ?? null, refspecs: positional.slice(1) };
}
