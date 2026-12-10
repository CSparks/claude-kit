#!/usr/bin/env node
// publish-ui-gate.test.mjs — a web UI source change or a missing ui/dist never stops a runtime publish: the Vite page server shows
// ui/src live and the resident server builds ui/dist itself (KIT-T1896). Run: node scripts/publish-ui-gate.test.mjs

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { currentRuntime, guardedPublish } from './runtime-publish.mjs';

const repo = mkdtempSync(join(tmpdir(), 'kit-uigate-'));
const runtimeRoot = mkdtempSync(join(tmpdir(), 'kit-uigate-runtime-'));
const git = (...a) => execFileSync('git', ['-C', repo, '-c', 'user.email=t@t', '-c', 'user.name=t', '-c', 'commit.gpgsign=false', ...a], { encoding: 'utf8' }).trim();
const write = (p, t) => { mkdirSync(join(repo, p, '..'), { recursive: true }); writeFileSync(join(repo, p), t); };

try {
  git('init', '-q');
  write('.claude-plugin/plugin.json', JSON.stringify({ name: 'claude-kit', version: '1.0.0' }));
  write('.codex-plugin/plugin.json', JSON.stringify({ name: 'claude-kit', version: '1.0.0' }));
  write('ui/package.json', '{}');
  write('ui/src/App.tsx', 'export {}\n');
  git('add', '-A'); git('commit', '-qm', 'ui sources, no ui/dist');
  const installed = { version: '1.0.0', gitCommitSha: git('rev-parse', 'HEAD') };
  const sha = git('rev-parse', '--short', 'HEAD');
  guardedPublish({ repo, runtimeRoot, installed, graceHours: 0, lines: [] });
  assert.equal(currentRuntime(runtimeRoot), realpathSync(join(runtimeRoot, sha)));
  console.log('  ok    a publish with web UI sources and no ui/dist moves current');
} finally {
  rmSync(repo, { recursive: true, force: true });
  rmSync(runtimeRoot, { recursive: true, force: true });
}
