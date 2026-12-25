#!/usr/bin/env node
// bootstrap.mjs — cross-platform installer (Windows, macOS, Linux). Node is the one
// runtime claude-kit already requires (the hooks are Node), so the installer is Node too
// — no bash/symlink assumptions (KIT-T011). bootstrap.sh is now a thin POSIX wrapper.
//
// Installs ONLY what a plugin can't reach (KIT-D013): the composed ~/.claude/CLAUDE.md
// (public base + private overlay), the PRIVATE overlay's own tooling, and the statusline.
// The PLUGIN owns the public tooling. LINK_TOOLING=1 restores the legacy full symlink
// install for machines that do NOT use the plugin.
//
//   node bootstrap.mjs                 # overlay mode: CLAUDE.md + private overlay + statusline
//   LINK_TOOLING=1 node bootstrap.mjs  # ALSO symlink the public tooling (non-plugin install)
//   node bootstrap.mjs --dry-run       # print what it would do, change nothing (same as DRY_RUN=1)

import {
  existsSync, mkdirSync, readdirSync, renameSync, rmSync, symlinkSync, lstatSync,
  copyFileSync, readFileSync, writeFileSync, chmodSync,
} from 'node:fs';
import { join, dirname } from 'node:path';
import { homedir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { readRegistry, gitRoot, adopted } from './hooks/lib.mjs';
import { repoMemoryDir, unifyMemory, memoryLinkCommand } from './hooks/memory-link.mjs';
import { runtimeCurrent } from './scripts/runtime-path.mjs';
import { linkPlugin } from './scripts/dev-link.mjs';
import { sourceHash, stampLine } from './scripts/composed-claude.mjs';

const DRY_RUN_FLAG = '--dry-run';
const ARGS = process.argv.slice(2);
const unknownArg = ARGS.find((a) => a !== DRY_RUN_FLAG);
if (unknownArg !== undefined) {
  console.error(`bootstrap: unknown argument ${unknownArg}; the only flag is ${DRY_RUN_FLAG}. Nothing was changed.`);
  process.exit(2);
}

const KIT = dirname(fileURLToPath(import.meta.url));
const CLAUDE = process.env.CLAUDE_HOME || join(homedir(), '.claude');
const DRY_RUN = ARGS.includes(DRY_RUN_FLAG) || process.env.DRY_RUN === '1';
const LINK_TOOLING = process.env.LINK_TOOLING === '1';

function ensureDir(dir) {
  if (!DRY_RUN) mkdirSync(dir, { recursive: true });
}

// Sessions run the tested, published copy (KIT-T450); the checkout in KIT is the writer's.
// Every kit path bootstrap installs or prints comes from SRC, so a half-edit never reaches a session.
const RUNTIME = runtimeCurrent({ ...process.env, CLAUDE_HOME: CLAUDE });
const SRC = RUNTIME || KIT;
const home = homedir();
const KIT_REF = (RUNTIME || KIT).replaceAll('\\', '/').replace(home.replaceAll('\\', '/'), '~');

for (const d of ['commands', 'agents', 'skills', 'hooks']) ensureDir(join(CLAUDE, d));

// Back up a real (non-symlink) file/dir before it's replaced by a link or generated file.
function backup(dst) {
  let st;
  try { st = lstatSync(dst); } catch { return; }
  if (st.isSymbolicLink()) { rmSync(dst, { force: true }); return; } // stale link: just drop it
  const bak = `${dst}.bak.${Date.now()}`;
  renameSync(dst, bak);
  console.log(`  backed up existing ${dst} -> ${bak}`);
}

// Link src -> dst. Directories use a junction (works on Windows with no privilege; the
// type arg is ignored on POSIX). File links fall back to a copy where the OS forbids a
// symlink (Windows without the symlink privilege), so the install never hard-fails.
function link(src, dst, type) {
  if (DRY_RUN) { console.log(`  [dry-run] ${dst} -> ${src}`); return; }
  backup(dst);
  try {
    symlinkSync(src, dst, type);
    console.log(`  linked ${dst}`);
  } catch (e) {
    if (type === 'file') {
      copyFileSync(src, dst);
      console.log(`  copied ${dst} (symlink unavailable: ${e.code})`);
    } else {
      throw e;
    }
  }
}

// kind: md | md-noreadme | dirs | mjs — link a layer's items; no-op if the dir is absent.
function linkItems(src, dst, kind) {
  if (!existsSync(src)) return;
  ensureDir(dst);
  for (const e of readdirSync(src, { withFileTypes: true })) {
    if (kind === 'dirs') {
      if (e.isDirectory()) link(join(src, e.name), join(dst, e.name), 'junction');
    } else if (kind === 'mjs') {
      if (e.isFile() && e.name.endsWith('.mjs')) link(join(src, e.name), join(dst, e.name), 'file');
    } else if (e.isFile() && e.name.endsWith('.md')) {
      if (kind === 'md-noreadme' && e.name === 'README.md') continue;
      link(join(src, e.name), join(dst, e.name), 'file');
    }
  }
}

// Compose ~/.claude/CLAUDE.md from an optional public base + optional overlay. Dormant
// until at least one source exists, so it never clobbers a hand-maintained global file.
function composeClaudeMd(privDir) {
  const out = join(CLAUDE, 'CLAUDE.md');
  const base = join(SRC, 'user-config', 'CLAUDE.global.md');
  const priv = join(privDir, 'CLAUDE.md');
  const hasBase = existsSync(base);
  const hasPriv = existsSync(priv);
  if (!hasBase && !hasPriv) return;
  if (DRY_RUN) {
    console.log(`  [dry-run] compose ${out} from ${[hasBase && 'base', hasPriv && 'private'].filter(Boolean).join(' ')}`);
    return;
  }
  backup(out);
  const baseText = hasBase ? readFileSync(base, 'utf8') : '';
  const privText = hasPriv ? readFileSync(priv, 'utf8') : '';
  let content = `<!-- GENERATED by claude-kit bootstrap.mjs (public base + private overlay). Edit the sources, not this file. -->\n${stampLine(sourceHash(baseText, privText))}\n`;
  if (hasBase) content += '\n' + baseText;
  if (hasPriv) content += '\n' + privText;
  if (RUNTIME) {
    const quotedRef = KIT_REF.replace(/^~/, '$HOME');
    content = content.replaceAll('"<kit>', () => `"${quotedRef}`).replaceAll('<kit>', () => KIT_REF);
  }
  writeFileSync(out, content);
  console.log(`  composed ${out}`);
}

// The installed plugin (hooks, commands, agents, skills, bin/q|t|cap) loads from the sealed runtime.
function relinkPlugin() {
  if (!RUNTIME) {
    console.log('No sealed runtime published (npm run publish:runtime) — the plugin install stays as it is.');
    return;
  }
  console.log(`  Sessions launched with \`claude --plugin-dir <dir>\` (a shell wrapper) load from <dir>, not the install: point that wrapper at ${RUNTIME}.`);
  if (DRY_RUN) { console.log(`  [dry-run] plugin install -> ${RUNTIME}`); return; }
  try {
    const r = linkPlugin({ claudeHome: CLAUDE, target: RUNTIME });
    console.log(r.action === 'linked' ? `  linked plugin install ${r.installPath} -> ${RUNTIME}` : `  plugin install already on ${RUNTIME}`);
  } catch (e) {
    console.log(`  plugin install not relinked: ${e.message}`);
  }
}

console.log(`claude-kit -> ${CLAUDE}  (from ${SRC})`);

if (LINK_TOOLING) {
  console.log('Public tooling (LINK_TOOLING=1, non-plugin install):');
  console.log('  WARNING: if the claude-kit PLUGIN is also installed, this DOUBLE-registers');
  console.log('  the same hooks/commands. Use the plugin OR LINK_TOOLING=1, never both (KIT-D013).');
  linkItems(join(SRC, 'commands'), join(CLAUDE, 'commands'), 'md');
  linkItems(join(SRC, 'agents'), join(CLAUDE, 'agents'), 'md-noreadme');
  linkItems(join(SRC, 'skills'), join(CLAUDE, 'skills'), 'dirs');
  linkItems(join(SRC, 'hooks'), join(CLAUDE, 'hooks'), 'mjs');
} else {
  relinkPlugin();
  console.log('Public tooling: provided by the PLUGIN (KIT-D013) — not symlinked.');
  console.log('  (Not using the plugin? Re-run with LINK_TOOLING=1 for the legacy symlink install.)');
}

link(join(SRC, 'user-config', 'statusline.sh'), join(CLAUDE, 'statusline.sh'), 'file');
if (!DRY_RUN) {
  try { chmodSync(join(SRC, 'user-config', 'statusline.sh'), 0o755); } catch { /* no-op on Windows */ }
}

const DATA = process.env.CLAUDE_DATA || '';
if (DATA && existsSync(join(DATA, 'overlay'))) {
  console.log(`Wiring overlay -> ${join(DATA, 'overlay')} (centralized)`);
  link(join(DATA, 'overlay'), join(CLAUDE, 'private'), 'junction');
}

const PRIV = process.env.CLAUDE_KIT_PRIVATE || join(CLAUDE, 'private');
if (existsSync(PRIV)) {
  console.log(`Private overlay -> ${CLAUDE}  (from ${PRIV}; private wins on name collisions)`);
  linkItems(join(PRIV, 'commands'), join(CLAUDE, 'commands'), 'md');
  linkItems(join(PRIV, 'agents'), join(CLAUDE, 'agents'), 'md-noreadme');
  linkItems(join(PRIV, 'skills'), join(CLAUDE, 'skills'), 'dirs');
  linkItems(join(PRIV, 'hooks'), join(CLAUDE, 'hooks'), 'mjs');
  if (existsSync(join(PRIV, 'statusline.sh'))) link(join(PRIV, 'statusline.sh'), join(CLAUDE, 'statusline.sh'), 'file');
  composeClaudeMd(PRIV);
  if (existsSync(join(PRIV, 'settings.private.json'))) {
    console.log(`  NOTE: merge ${join(PRIV, 'settings.private.json')} into ${join(CLAUDE, 'settings.json')} (after settings.recommended.json)`);
  }
} else {
  console.log(`No private overlay (set CLAUDE_KIT_PRIVATE, or create ${join(CLAUDE, 'private')}) — public kit only.`);
  composeClaudeMd(PRIV);
}

// KIT-T016 / KIT-D016+D002: unify each project's harness auto-memory with its committed
// .claude/memory as part of (re)bootstrap, so a fresh machine is enforced into the linked state
// instead of relying on a remembered manual step. Idempotent + cross-platform (junction on
// Windows, symlink elsewhere — unifyMemory picks). Heals every project the registry knows on this
// machine, plus the cwd if bootstrap is run from inside an adopted repo (the first-adoption case,
// before the registry has an entry). A genuine split (both copies real + differing) is reported,
// never clobbered. Honors DRY_RUN. Fail-open: a per-project slip never aborts the install.
function unifyProjectMemory() {
  const roots = new Set();
  try {
    for (const repo of Object.values(readRegistry().projects)) if (repo) roots.add(repo);
  } catch { /* no registry yet — cwd path below still covers first adoption */ }
  try {
    const here = gitRoot();
    if (here && adopted(here)) roots.add(here);
  } catch { /* not in a repo */ }
  const targets = [...roots].filter((r) => existsSync(repoMemoryDir(r)));
  if (!targets.length) return;
  console.log('Project memory unification (KIT-D016 — harness memory → committed .claude/memory):');
  for (const r of targets) {
    if (DRY_RUN) { console.log(`  [dry-run] unify ${r}`); continue; }
    const m = unifyMemory(r);
    if (m.action === 'linked') console.log(`  linked ${m.harnessDir} -> ${m.repoDir}`);
    else if (m.action === 'none') console.log(`  ok (already unified): ${r}`);
    else if (m.action === 'diverged') console.log(`  !! SPLIT (not touched): ${m.harnessDir} differs from ${m.repoDir} — reconcile, then: ${memoryLinkCommand(r)}`);
    else console.log(`  !! could not link ${m.harnessDir} -> ${m.repoDir}; do it manually: ${memoryLinkCommand(r)}`);
  }
}
unifyProjectMemory();

const capScript = join(SRC, 'scripts', 'cap.mjs');
console.log('');
if (process.platform === 'win32') {
  console.log('Add a `cap` shortcut to your PowerShell profile ($PROFILE):');
  console.log(`  function cap { node "${capScript}" @args }`);
} else {
  console.log('Add this to your shell rc (~/.zshrc on mac, ~/.bashrc on Linux):');
  console.log(`  cap(){ node "${capScript}" "$@"; }`);
}
console.log('');
if (LINK_TOOLING) {
  console.log(`Non-plugin install: merge user-config/settings.recommended.json into ${join(CLAUDE, 'settings.json')}`);
  console.log('(it enables the statusline + pre-allows the cap/init scripts; the hooks run with the plugin only).');
} else {
  console.log('Plugin install: hooks/commands come from the plugin (no settings.json hook wiring needed).');
  console.log(`For the statusline only, enable it in ${join(CLAUDE, 'settings.json')} (see user-config/settings.recommended.json).`);
}
console.log('');
console.log(`Per project (inside the repo):  node ${join(SRC, 'scripts', 'init-project.mjs')} --here`);
console.log('Done.');
