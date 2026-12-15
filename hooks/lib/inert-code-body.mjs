// inert-code-body.mjs — proves that a node or python body cannot run a command (KIT-T1973).
//   provenInert(code, kind) -> boolean   kind: 'python' | 'node' | 'any' (both rule sets, for text of unknown language)
// An allowlist: true only when every import names a module known not to run commands and no name that reaches a command by
// reflection appears. Anything else is not proven, and the caller keeps the body in the scanned line. A file write the code makes is
// no concern here: codeHit judges it. The rules read the raw text, quotes and comments included, so a form hidden in a string
// is still seen.

const PYTHON_MODULES = new Set(['json', 're', 'sys', 'math', 'cmath', 'collections', 'itertools', 'functools', 'datetime', 'time', 'calendar',
  'csv', 'string', 'textwrap', 'statistics', 'pathlib', 'typing', 'dataclasses', 'enum', 'hashlib', 'hmac', 'base64', 'binascii', 'random',
  'decimal', 'fractions', 'heapq', 'bisect', 'copy', 'pprint', 'io', 'glob', 'fnmatch', 'difflib', 'unicodedata', 'zlib', 'gzip', 'struct',
  'uuid', 'shutil', 'tempfile', 'argparse', 'html', 'xml', 'configparser', 'tomllib', 'abc', 'contextlib', 'warnings', 'traceback', 'secrets',
  'zipfile', 'tarfile', 'locale', 'urllib', 'os']);
const NODE_MODULES = new Set(['fs', 'path', 'util', 'os', 'url', 'crypto', 'assert', 'readline', 'zlib', 'buffer', 'string_decoder', 'events',
  'stream', 'querystring', 'perf_hooks', 'fs/promises', 'path/posix', 'path/win32']);
const OS_SAFE = 'path|getcwd|listdir|environ|getenv|sep|linesep|walk|scandir|stat|name|cpu_count|getpid|makedirs|mkdir|remove|unlink|rename|replace|rmdir|curdir|pardir|fspath|fsencode|fsdecode';
const PYTHON_IMPORT = /\bimport\s+([\w.]+(?:\s+as\s+\w+)?(?:\s*,\s*[\w.]+(?:\s+as\s+\w+)?)*)/g;
const PYTHON_FROM = /\bfrom\s+([\w.]+)\s+import\s+([\w*, ()\t]+)/g;
const PYTHON_NAMES = /\b(?:getattr|setattr|delattr|vars|globals|locals|eval|exec|compile|breakpoint|attrgetter|methodcaller)\b|\._|\b__(?!(?:name|main|file|doc|version)__)\w+__/;
const OS_USE = new RegExp(String.raw`\bos\b(?!\.(?:${OS_SAFE})\b)`);
const NODE_NAMES = /\b(?:eval|Function|constructor|__proto__|globalThis|global|Reflect|Proxy|mainModule|binding|dlopen|child_process|exec|execSync|spawn)\b|\bimport\s*\(|\bprocess\b(?!\.(?:argv|env|cwd|stdout|stderr|stdin|exit|exitCode|platform|version|versions|hrtime|nextTick|on|once|memoryUsage|uptime|pid|arch|title)\b)/;
const COMPUTED_MEMBER = /\[[^\]]*(?:\+|\$\{|fromCharCode|atob|Buffer|join|concat|replace|slice|split)[^\]]*\]/;
const NODE_REQUIRE = /\brequire\b(?!\s*\(\s*(['"])([^'"`\\$]*)\1\s*\))/;
const NODE_REQUIRE_ALL = /\brequire\s*\(\s*(['"])([^'"`\\$]*)\1\s*\)/g;
const NODE_IMPORT = /\bimport\b(?:[^;\n'"]*?\bfrom)?\s*(['"])([^'"`\\$]*)\1/g;
const NODE_ANY_IMPORT = /\bimport\b/g;
const NODE_PREFIX = /^node:/;

const root = (name) => name.split('.')[0];

function pythonImportsSafe(code) {
  for (const [, list] of code.replace(PYTHON_FROM, ' ').matchAll(PYTHON_IMPORT)) {
    for (const item of list.split(',')) {
      const [module, alias] = item.trim().split(/\s+as\s+/);
      if (!PYTHON_MODULES.has(root(module)) || (root(module) === 'os' && alias)) return false;
    }
  }
  for (const [, module, names] of code.matchAll(PYTHON_FROM)) {
    if (!PYTHON_MODULES.has(root(module))) return false;
    if (root(module) === 'os' && !names.split(/[\s,()]+/).filter(Boolean).every((name) => new RegExp(`^(?:${OS_SAFE})$`).test(name))) return false;
  }
  return true;
}

const pythonInert = (code) => pythonImportsSafe(code)
  && !PYTHON_NAMES.test(code)
  && !OS_USE.test(code.replace(PYTHON_FROM, ' ').replace(PYTHON_IMPORT, ' '));

function nodeInert(code) {
  if (NODE_NAMES.test(code) || COMPUTED_MEMBER.test(code) || NODE_REQUIRE.test(code)) return false;
  const modules = [...code.matchAll(NODE_REQUIRE_ALL), ...code.matchAll(NODE_IMPORT)].map((m) => m[2].replace(NODE_PREFIX, ''));
  const imports = [...code.matchAll(NODE_ANY_IMPORT)].length;
  return modules.every((name) => NODE_MODULES.has(name)) && [...code.matchAll(NODE_IMPORT)].length >= imports;
}

export function provenInert(code, kind = 'any') {
  const text = String(code);
  if (kind === 'python') return pythonInert(text);
  if (kind === 'node') return nodeInert(text);
  return pythonInert(text) && nodeInert(text);
}
