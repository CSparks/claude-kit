#!/usr/bin/env node
// PostToolUse (Write|Edit) — copy-paste detector (jscpd) over the edited file's
// directory; cross-language DRY enforcer. Never blocks; warns on duplication
// above threshold and records the gap. Node port of the bash version, which
// silently no-opped (its `python - <<heredoc` ate the payload off stdin) and
// whose gap-dedup key never matched the log format.

import { existsSync } from 'node:fs';
import { dirname } from 'node:path';
import { payload, VENDORED, fileExt, nodeCli, runStatus, logGap, projectRoot, pathExcluded, excludeFooter, legacyDir } from '../lib.mjs';
import { underLegacy } from '../lib/legacy-paths.mjs';

const TAIL = 30;
// The scan's settings: rust/crates/kit-files/src/duplicates.rs.
const IGNORED_DIRS = ['node_modules', 'dist', 'build', 'target', '.venv', 'vendor'];
const SKIP_EXT = new Set(['lock', 'sum', 'json', 'md', 'yaml', 'yml', 'xml', 'csv', 'txt']);
const scanArgs = (folder, ignored) => [
  '--threshold', '5', '--min-lines', '8', '--min-tokens', '50', '--reporters', 'consoleFull', '--ignore', ignored.join(','), folder,
];

const p = await payload();
const file = (p.tool_input && p.tool_input.file_path) || '';
if (!file || !existsSync(file)) process.exit(0);

const norm = file.replace(/\\/g, '/');
if (VENDORED.test(norm)) process.exit(0);
const ext = fileExt(norm);
if (SKIP_EXT.has(ext)) process.exit(0);

const dir = dirname(file);
// KIT-T051: a path glob under `duplication` (or '*') exempts this file from the DRY warn.
const root = projectRoot(dir);
if (pathExcluded(root, 'duplication', file)) process.exit(0);
// Frozen legacy code (KIT-T989) is neither judged nor part of the corpus a new file is compared against.
const legacy = legacyDir(root);
if (underLegacy(root, legacy, file)) process.exit(0);
const ignored = [...IGNORED_DIRS, ...(legacy ? [legacy] : [])].map((d) => `**/${d}/**`);
const bin = nodeCli('jscpd', dir);
if (!bin) {
  logGap('missing-tool', projectRoot(dir), 'jscpd not installed (install: npm install -g jscpd)');
  process.exit(0);
}

const { code, out } = runStatus(
  process.execPath,
  [bin, '--silent', ...scanArgs(dir, ignored)],
  dir,
);

// jscpd exits non-zero when duplication exceeds --threshold. Require a genuine
// report in the output too, so a spawn failure (empty output) never false-warns.
if (code !== 0 && /duplicated lines/i.test(out)) {
  process.stderr.write(
    `WARN [jscpd] duplication detected in ${dir}:\n` +
      out.split('\n').filter(Boolean).slice(-TAIL).map((l) => '  ' + l).join('\n') +
      '\n' +
      excludeFooter('duplication'),
  );
  logGap('duplication-warned', dir, 'jscpd flagged duplication above threshold');
}
process.exit(0);
