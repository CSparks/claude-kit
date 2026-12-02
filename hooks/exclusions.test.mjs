// Automated test for the unified exclusion system (KIT-T051). Asserts that a
// magic-numbers violation in pre-write.mjs IS suppressed by (a) a .claude-kit-ignore.yaml
// path glob and (b) an in-source start/end block marker; is NOT suppressed elsewhere; and
// that an un-excluded check still HALTS (exit 2). Also covers the lib helpers directly.
// Run: node hooks/exclusions.test.mjs

import { spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import {
  loadIgnoreConfig,
  pathExcluded,
  markerExcludedLines,
  excludeFooter,
} from './lib.mjs';

const HOOK = fileURLToPath(new URL('./pre-write.mjs', import.meta.url));
const fixtures = [];
let failures = 0;

function expect(name, actual, wanted) {
  const ok = actual === wanted;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  (got=${JSON.stringify(actual)}, want=${JSON.stringify(wanted)})`);
  if (!ok) failures++;
}

// A throwaway repo under the temp dir. It must be a real git repo: a temp-dir tree with no git root is a scratchpad, whose
// files pre-write never lints for magic numbers (KIT-T1385).
function makeRepo(ignoreYaml) {
  const d = mkdtempSync(join(realpathSync.native(tmpdir()), 'kit-excl-')) /* long form: git reports it */;
  fixtures.push(d);
  spawnSync('git', ['init', '-q'], { cwd: d });
  mkdirSync(join(d, 'src', 'gen'), { recursive: true });
  mkdirSync(join(d, 'src', 'other'), { recursive: true });
  if (ignoreYaml != null) writeFileSync(join(d, '.claude-kit-ignore.yaml'), ignoreYaml);
  return d;
}

// Run pre-write against a synthetic file payload; return the exit code.
function runPreWrite(root, relPath, content) {
  const r = spawnSync(process.execPath, [HOOK], {
    cwd: root,
    input: JSON.stringify({ tool_input: { file_path: join(root, relPath), content } }),
    encoding: 'utf8',
  });
  return r.status;
}

// Run pre-write against an Edit payload (fragment, not whole file); return the exit code.
function runEdit(root, absPath, oldString, newString) {
  const r = spawnSync(process.execPath, [HOOK], {
    cwd: root,
    input: JSON.stringify({ tool_input: { file_path: absPath, old_string: oldString, new_string: newString } }),
    encoding: 'utf8',
  });
  return r.status;
}

// A bare magic constant on a non-declaration line — the canonical violation.
const OFFENDING = 'function f(x) {\n  return x * 1337;\n}\n';

try {
  // --- 1. un-excluded check still HALTS ---------------------------------------
  const plain = makeRepo(null);
  expect('un-excluded magic number halts (exit 2)', runPreWrite(plain, 'src/other/a.ts', OFFENDING), 2);

  // --- 2. suppressed by a .claude-kit-ignore.yaml path glob -------------------
  const globbed = makeRepo('magic-numbers:\n  - src/gen/**\n');
  expect('yaml glob suppresses under the path', runPreWrite(globbed, 'src/gen/a.ts', OFFENDING), 0);
  expect('yaml glob does NOT suppress elsewhere', runPreWrite(globbed, 'src/other/a.ts', OFFENDING), 2);

  // --- 3. suppressed by an in-source start/end block marker -------------------
  const marked = makeRepo(null);
  const blockMarked =
    'function f(x) {\n' +
    '  // claude-kit-ignore-start magic-numbers\n' +
    '  return x * 1337;\n' +
    '  // claude-kit-ignore-end\n' +
    '}\n';
  expect('in-source block marker suppresses', runPreWrite(marked, 'src/other/b.ts', blockMarked), 0);

  // a marker for a DIFFERENT check-id must NOT suppress magic-numbers
  const wrongId =
    'function f(x) {\n' +
    '  return x * 1337; // claude-kit-ignore file-length\n' +
    '}\n';
  expect('marker for another id does not suppress', runPreWrite(marked, 'src/other/c.ts', wrongId), 2);

  // catch-all 'all' marker DOES suppress
  const allMarked =
    'function f(x) {\n' +
    '  return x * 1337; // claude-kit-ignore all\n' +
    '}\n';
  expect("trailing 'all' marker suppresses", runPreWrite(marked, 'src/other/d.ts', allMarked), 0);

  // --- 4. lib helpers directly ------------------------------------------------
  const cfgRepo = makeRepo('magic-numbers:\n  - "src/**/geometry/**"\n"*":\n  - vendor/**\n');
  const cfg = loadIgnoreConfig(cfgRepo);
  expect('loadIgnoreConfig parses the check key', Array.isArray(cfg['magic-numbers']), true);
  expect('loadIgnoreConfig parses the catch-all key', Array.isArray(cfg['*']), true);
  expect('pathExcluded matches ** glob', pathExcluded(cfgRepo, 'magic-numbers', join(cfgRepo, 'src', 'a', 'geometry', 'b.ts')), true);
  expect('pathExcluded rejects a non-match', pathExcluded(cfgRepo, 'magic-numbers', join(cfgRepo, 'src', 'a', 'b.ts')), false);
  expect("catch-all '*' applies to any check", pathExcluded(cfgRepo, 'file-length', join(cfgRepo, 'vendor', 'x.ts')), true);
  expect('missing config is empty (fail-open)', Object.keys(loadIgnoreConfig(makeRepo(null))).length, 0);

  const src = 'a\n# claude-kit-ignore-start magic-numbers\nb\nc\n# claude-kit-ignore-end\nd\n';
  const m = markerExcludedLines(src, 'magic-numbers');
  expect('markerExcludedLines: block lines are 3 and 4', [...m.lines].sort((x, y) => x - y).join(','), '3,4');
  expect('markerExcludedLines: not whole-file', m.wholeFile, false);
  const wholeFile = markerExcludedLines('-- claude-kit-ignore-file all\nx\n', 'magic-numbers');
  expect('markerExcludedLines: -- file marker → whole file', wholeFile.wholeFile, true);

  const footer = excludeFooter('magic-numbers');
  expect('excludeFooter names the check-id', footer.includes('id: magic-numbers'), true);
  expect('excludeFooter shows the yaml surface', footer.includes('.claude-kit-ignore.yaml'), true);
  expect('excludeFooter shows the marker surface', footer.includes('claude-kit-ignore-start magic-numbers'), true);

  // --- 5. file-length is measured on the RESULT of an Edit, not the fragment (KIT-T121) --
  // Before the fix the gate sized `new_string`, so a two-line Edit onto an already-huge
  // file always looked tiny and files grew past the hard limit unchecked.
  const lenRepo = makeRepo(null);
  const huge = join(lenRepo, 'src', 'other', 'huge.ts');
  writeFileSync(huge, 'const a = someCall();\n'.repeat(700));
  // KIT-T857: an oversized file takes an edit that does not grow it or adds <= 3 net lines.
  const line = 'const a = someCall();\n';
  const grow = (n) => line + 'const b = someCall();\n'.repeat(n);
  expect('file-length: oversized file, net +1 line is allowed', runEdit(lenRepo, huge, line, grow(1)), 0);
  expect('file-length: oversized file, net +3 lines is allowed', runEdit(lenRepo, huge, line, grow(3)), 0);
  expect('file-length: oversized file, net +4 lines BLOCKS', runEdit(lenRepo, huge, line, grow(4)), 2);
  expect('file-length: oversized file, net 0 (rewrite in place) is allowed',
    runEdit(lenRepo, huge, line, 'const c = someCall();\n'), 0);
  expect('file-length: oversized file, shrinking edit is allowed', runEdit(lenRepo, huge, line + line, line), 0);

  const edge = join(lenRepo, 'src', 'other', 'edge.ts');
  writeFileSync(edge, line.repeat(599));
  expect('file-length: under -> over the hard limit BLOCKS even by +1', runEdit(lenRepo, edge, line, grow(1)), 2);

  const small = join(lenRepo, 'src', 'other', 'small.ts');
  writeFileSync(small, 'const a = someCall();\n'.repeat(10));
  expect('file-length: the same Edit onto a small file is allowed',
    runEdit(lenRepo, small, 'const a = someCall();\n', 'const a = someCall();\nconst b = someCall();\n'), 0);

  // A fragment big enough to trip the gate on its own must NOT block when the file it
  // lands in stays small — proof the check reads the result rather than the payload.
  expect('file-length: an over-limit FRAGMENT is judged by the resulting file',
    runEdit(lenRepo, small, 'const a = someCall();\n', 'const a = someCall();\n'), 0);

  // An Edit whose old_string is absent leaves the file unchanged — must not block.
  expect('file-length: a stale (non-matching) Edit does not block',
    runEdit(lenRepo, small, 'no-such-anchor-in-file', 'x\n'), 0);

  // --- 6. config/infra literals are not magic numbers (KIT-T114) -----------------------
  // A Dockerfile EXPOSE, an nginx listen port and a bootstrap key size are REQUIRED
  // literals — none can be replaced by a named constant, so the gate must not block them.
  const infra = makeRepo(null);
  expect('magic-numbers: nginx .conf listen port is allowed',
    runPreWrite(infra, 'src/other/nginx.conf', 'server {\n  listen 443 ssl;\n  listen 80;\n}\n'), 0);
  expect('magic-numbers: Dockerfile EXPOSE is allowed',
    runPreWrite(infra, 'Dockerfile', 'FROM node:22\nEXPOSE 3000\n'), 0);
  expect('magic-numbers: a suffixed Dockerfile.prod is allowed',
    runPreWrite(infra, 'Dockerfile.prod', 'FROM node:22\nEXPOSE 8443\n'), 0);
  expect('magic-numbers: a PowerShell literal is allowed',
    runPreWrite(infra, 'src/other/deploy.ps1', '$data | ConvertTo-Json -Depth 5\nStart-Sleep 30\n'), 0);

  // The exemption is scoped to magic-numbers ONLY — a shell-like script still gets the
  // rot-marker check. Asserting that requires the literal token, so this one line is
  // marker-excluded, the same dogfood pre-write.mjs applies to its own check definitions.
  // claude-kit-ignore-start todo-markers
  expect('rot markers still block in a PowerShell script',
    runPreWrite(infra, 'src/other/rot.ps1', '# TODO: finish this\n'), 2);
  // claude-kit-ignore-end

  // And real source is untouched by the widened config family.
  expect('magic-numbers: a bare literal in .ts still blocks',
    runPreWrite(infra, 'src/other/logic.ts', 'function f(x) {\n  return x * 1337;\n}\n'), 2);

  // --- 7. a file-level marker carrying trailing prose / several ids (KIT-T111) ---------
  const trailing = makeRepo(null);
  expect('file marker with trailing em-dash prose still excludes',
    runPreWrite(trailing, 'src/other/shader.wgsl',
      '// claude-kit-ignore-file magic-numbers — shader constants\nfn f() { return 1337.0 * 42.0; }\n'), 0);
  expect('file marker naming several ids excludes each of them',
    markerExcludedLines('// claude-kit-ignore-file magic-numbers, todo-markers\nx\n', 'todo-markers').wholeFile, true);
  expect('prose after the ids is not read as an id',
    markerExcludedLines('// claude-kit-ignore-file todo-markers — tuned all by ear\nx\n', 'magic-numbers').wholeFile, false);

  // --- 8. an Edit is judged against the POST-EDIT file, markers included (KIT-T155) ----
  // The fragment alone shows neither the line-1 file marker nor the enclosing start/end
  // block, so before the fix an Edit onto already-excluded lines was falsely blocked.
  const editRepo = makeRepo(null);
  const blocked = join(editRepo, 'src', 'other', 'spec.h');
  writeFileSync(blocked,
    'struct S {\n' +
    '  // claude-kit-ignore-start magic-numbers\n' +
    '  place(17, 91, 233);\n' +
    '  // claude-kit-ignore-end\n' +
    '};\n');
  expect('Edit inside an ignore block is allowed',
    runEdit(editRepo, blocked, 'place(17, 91, 233);', 'place(19, 95, 241);'), 0);

  const fileMarked = join(editRepo, 'src', 'other', 'common.wgsl');
  writeFileSync(fileMarked,
    '// claude-kit-ignore-file magic-numbers — shader constants\n' +
    'fn f() { return 1337.0; }\n');
  expect('Edit under a file-level marker is allowed',
    runEdit(editRepo, fileMarked, 'return 1337.0;', 'return 4242.0;'), 0);

  // Negative control: the SAME file, edited OUTSIDE the ignore block, still blocks.
  expect('Edit outside the ignore block still blocks',
    runEdit(editRepo, blocked, 'struct S {', 'struct S {\n  loose(4242);'), 2);

  // --- 9. patch/diff bodies are quotations of source, not source (KIT-T231) -----------
  const patchRepo = makeRepo(null);
  const PATCH_BODY =
    '--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,3 +1,3 @@\n-  return x * 1337;\n+  return x * 4242;\n';
  expect('magic-numbers: a .patch body is allowed',
    runPreWrite(patchRepo, 'src/other/staged.patch', PATCH_BODY), 0);
  expect('magic-numbers: a .diff body is allowed',
    runPreWrite(patchRepo, 'src/other/staged.diff', PATCH_BODY), 0);

  // --- 10. a write into a not-yet-existing folder still reads the repo-root ignore (KIT-T302) ----
  // git can't run in the missing directory; the root comes from the nearest existing ancestor,
  // not the crate dir (Cargo.toml) the project-marker walk lands on.
  const newDir = makeRepo('magic-numbers:\n  - sub/**/new/*.ts\n');
  spawnSync('git', ['init', '-q'], { cwd: newDir });
  mkdirSync(join(newDir, 'sub', 'a'), { recursive: true });
  writeFileSync(join(newDir, 'sub', 'a', 'Cargo.toml'), '[package]\n');
  expect('new folder: the repo-root yaml glob suppresses', runPreWrite(newDir, 'sub/a/new/a.ts', OFFENDING), 0);
  expect('new folder: a path outside the glob is still checked', runPreWrite(newDir, 'sub/a/other/a.ts', OFFENDING), 2);
} finally {
  for (const d of fixtures) {
    try { rmSync(d, { recursive: true, force: true }); } catch { /* best effort */ }
  }
}

console.log(failures ? `\n${failures} FAIL` : '\nall pass');
process.exit(failures ? 1 : 0);
