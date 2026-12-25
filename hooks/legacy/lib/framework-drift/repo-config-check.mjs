// framework-drift/repo-config-check.mjs — whether a repository's own config can name a program git would run (KIT-T2036, KIT-T2052).
//
//   inertConfig(text) -> true when every key of a git config file is on the allowlist below and none is an include
//
// The census runs git in repositories that are registered but whose config it did not write. Git runs repository-defined code only
// through config: a filter driver, a textconv or external diff, an fsmonitor, a pager, an alias, a merge driver, a remote helper,
// `submodule.<n>.update=!cmd`, or an `include` that pulls in any of them. This is an allowlist, not a list of those keys: a key that
// is not named here (known or new) makes the file unverified, so the class is closed by construction. Attribute files only NAME a
// driver whose command lives in config, so a repository whose config passes has no driver to run. Anything that does not parse as
// plain `key = value` lines under `[section]` or `[section "name"]` headers (a continuation line, a stray character) is refused too.

const CORE_KEYS = new Set(['repositoryformatversion', 'filemode', 'bare', 'logallrefupdates', 'symlinks', 'ignorecase', 'precomposeunicode', 'longpaths',
  'autocrlf', 'eol', 'safecrlf', 'worktree', 'hookspath', 'trustctime', 'protectntfs', 'protecthfs', 'untrackedcache', 'sparsecheckout', 'sparsecheckoutcone']);
const ALLOWED = new Map([
  ['core', CORE_KEYS],
  ['remote', new Set(['url', 'fetch', 'pushurl', 'push', 'tagopt', 'prune'])],
  ['branch', new Set(['remote', 'merge', 'rebase', 'pushremote', 'description', 'vscode-merge-base'])],
  ['submodule', new Set(['url', 'active', 'branch'])],
  ['user', new Set(['name', 'email', 'signingkey'])],
  ['init', new Set(['defaultbranch'])],
  ['pull', new Set(['rebase', 'ff'])],
  ['push', new Set(['default', 'autosetupremote'])],
  ['extensions', new Set(['worktreeconfig', 'objectformat'])],
]);
const HEADER = /^\s*\[\s*([A-Za-z][A-Za-z0-9.-]*)(?:\s+"(?:[^"\\]|\\.)*")?\s*\]\s*(.*)$/;
const ENTRY = /^\s*([A-Za-z][A-Za-z0-9-]*)\s*(?:=.*)?$/;
const COMMENT = /^\s*(?:[#;].*)?$/;
const CONTINUATION = /\\\s*$/;

export function inertConfig(text) {
  let keys = null;
  for (const line of String(text).split(/\r?\n/)) {
    if (CONTINUATION.test(line)) return false;
    const header = HEADER.exec(line);
    if (header) {
      keys = ALLOWED.get(header[1].toLowerCase()) ?? null;
      if (!keys) return false;
      const rest = header[2].trim();
      if (rest && !COMMENT.test(rest) && !entryAllowed(rest, keys)) return false;
      continue;
    }
    if (COMMENT.test(line)) continue;
    if (!keys || !entryAllowed(line, keys)) return false;
  }
  return true;
}

function entryAllowed(line, keys) {
  const entry = ENTRY.exec(line);
  return Boolean(entry) && keys.has(entry[1].toLowerCase());
}
