// code-graph-rust-extract.mjs — what one Rust file reaches by path (KIT-T1627), read from its
// whole text so a `use` spread over lines is one statement. rustImports(text) gives `imports`
// (`use` leaf paths, braces expanded; `mod x` or `mod x @rel.rs` per out-of-line module),
// `paths` (qualified paths in code) and `reexports` ({ name, spec } per `pub use`, name `*` for a
// glob). Paths inside an inline `mod name { .. }` are rewritten to file level (toFileLevel).

// Comments, string and char literals blanked to spaces, keeping every offset and newline.
function sanitize(text) {
  const out = text.split('');
  const blank = (from, to) => { for (let k = from; k < to; k++) if (out[k] !== '\n') out[k] = ' '; };
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    const d = text[i + 1];
    if (c === '/' && d === '/') {
      const end = text.indexOf('\n', i);
      const stop = end === -1 ? n : end;
      blank(i, stop);
      i = stop;
    } else if (c === '/' && d === '*') {
      let depth = 0;
      const start = i;
      do {
        if (text[i] === '/' && text[i + 1] === '*') { depth++; i += 2; }
        else if (text[i] === '*' && text[i + 1] === '/') { depth--; i += 2; }
        else i++;
      } while (i < n && depth > 0);
      blank(start, i);
    } else if (c === 'r' && (d === '"' || d === '#') && !/\w/.test(text[i - 1] || '')) {
      const raw = /r(?<hashes>#*)"/y;
      raw.lastIndex = i;
      const m = raw.exec(text);
      if (!m) { i++; continue; }
      const { hashes } = m.groups;
      const close = text.indexOf('"' + hashes, i + m[0].length);
      const stop = close === -1 ? n : close + 1 + hashes.length;
      blank(i + m[0].length, stop - 1 - hashes.length);
      i = stop;
    } else if (c === '"') {
      let j = i + 1;
      while (j < n && text[j] !== '"') j += text[j] === '\\' ? 2 : 1;
      blank(i + 1, j);
      i = j + 1;
    } else if (c === "'") {
      const ch = /'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'/y;
      ch.lastIndex = i;
      const m = ch.exec(text);
      if (m) { blank(i + 1, i + m[0].length - 1); i += m[0].length; } else i++;
    } else i++;
  }
  return out.join('');
}

const joinPath = (a, b) => (a && b ? `${a}::${b}` : a || b);

function splitTop(s) {
  const parts = [];
  let depth = 0;
  let cur = '';
  for (const ch of s) {
    if (ch === '{') depth++;
    if (ch === '}') depth--;
    if (ch === ',' && depth === 0) { parts.push(cur); cur = ''; } else cur += ch;
  }
  parts.push(cur);
  return parts;
}

// One `use` body expanded into its leaf paths: `a::{b, c::{d as e, self}}` gives a::b, a::c::d
// (alias e) and a::c.
export function expandUse(body, prefix = '') {
  const s = body.replace(/\s+/g, ' ').trim();
  if (!s) return [];
  const open = s.indexOf('{');
  if (open >= 0) {
    const head = s.slice(0, open).replace(/\s/g, '').replace(/::$/, '');
    const inner = s.slice(open + 1, s.lastIndexOf('}'));
    return splitTop(inner).flatMap((part) => expandUse(part, joinPath(prefix, head)));
  }
  const { path, alias } = s.match(/^(?<path>.*?)(?:\s+as\s+(?<alias>\w+))?$/).groups;
  const leaf = path.replace(/\s/g, '');
  return [{ path: joinPath(prefix, leaf === 'self' ? '' : leaf), alias }];
}

// A path written inside `depth` inline modules, as seen from the file's own module: `super::x`
// one level down becomes `self::x`, a bare first segment can only be a crate (`::name`), and a
// path that stays inside the file gives null.
export function toFileLevel(path, depth) {
  if (!depth || path.startsWith('::') || path.startsWith('crate::') || path === 'crate') return path;
  const segs = path.split('::');
  if (segs[0] === 'self') return null;
  let ups = 0;
  while (segs[ups] === 'super') ups++;
  if (ups === 0) return '::' + path;
  if (ups < depth) return null;
  const rest = segs.slice(ups);
  return [...(ups === depth ? ['self'] : Array(ups - depth).fill('super')), ...rest].join('::');
}

const TOKEN = new RegExp([
  /#\[\s*path\s*=\s*"(?<attr>[^"]*)"\s*\]/.source,
  /\b(?<pub>pub(?:\s*\([^)]*\))?\s+)?use\s+(?<use>[^;]+);/.source,
  /\b(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(?<mod>[A-Za-z_]\w*)\s*(?<modEnd>[;{])/.source,
  /(?<![\w:$])(?<qualified>(?:crate|super|self|[a-z_][a-z0-9_]*)(?:::[A-Za-z_]\w*)+)/.source,
  /(?<brace>[{}])/.source,
].join('|'), 'gd');

export function rustImports(text) {
  const clean = sanitize(text);
  const imports = new Set();
  const paths = new Set();
  const reexports = [];
  const inline = [];
  let braces = 0;
  let pathAttr = null;
  for (const m of clean.matchAll(TOKEN)) {
    const g = m.groups;
    const depth = inline.length;
    if (g.attr !== undefined) {
      const [from, to] = m.indices.groups.attr;
      pathAttr = text.slice(from, to);
      continue;
    }
    if (g.use !== undefined) {
      for (const { path, alias } of expandUse(g.use)) {
        const spec = toFileLevel(path, depth);
        if (!spec) continue;
        const leaf = spec.split('::').pop();
        const target = leaf === '*' ? spec.replace(/::\*$/, '') : spec;
        imports.add(target);
        if (g.pub) reexports.push({ name: leaf === '*' ? '*' : alias || leaf, spec: target });
      }
    } else if (g.mod !== undefined) {
      if (g.modEnd === '{') { inline.push(braces); braces++; }
      else if (depth === 0) imports.add(pathAttr ? `mod ${g.mod} @${pathAttr}` : `mod ${g.mod}`);
    } else if (g.qualified !== undefined) {
      const spec = toFileLevel(g.qualified, depth);
      if (spec) paths.add(spec);
    } else if (g.brace === '{') braces++;
    else if (g.brace === '}') {
      braces--;
      if (inline.length && inline[inline.length - 1] === braces) inline.pop();
    }
    pathAttr = null;
  }
  return { imports: [...imports].sort(), paths: [...paths].sort(), reexports };
}
