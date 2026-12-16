// inert-code-body.mjs — proves that a node or python body cannot run a command (KIT-T1973, KIT-T1975).
//   provenInert(code, kind) -> boolean   kind: 'python' | 'node' | 'any' (both rule sets, for text of unknown language)
// An exact grammar, not a filter: true only for text that is ASCII, holds no line continuation, imports only through whole-line
// statements of a fixed form naming allowlisted modules, and uses no name that reaches a command by reflection. Everything else,
// a string or comment that merely says `import` included, is not proven and the caller keeps the body in the scanned line. A file
// write the code makes is no concern here: codeHit judges it. The rules read the raw text, so a form hidden in a string is seen.

const NON_ASCII = /[^\x00-\x7f]/;
const CONTINUATION = /\\\r?\n/;
const NAME = String.raw`[A-Za-z_]\w*`;
const MODULE = String.raw`${NAME}(?:\.${NAME})*`;
const ALIASED = (item) => String.raw`${item}(?:[ \t]+as[ \t]+${NAME})?`;
const LIST = (item) => String.raw`${ALIASED(item)}(?:[ \t]*,[ \t]*${ALIASED(item)})*`;
const IMPORT_WORD = /\bimport\b/;

const PYTHON_MODULES = new Set(['json', 're', 'sys', 'math', 'collections', 'itertools', 'functools', 'datetime', 'time', 'csv', 'string', 'textwrap',
  'statistics', 'pathlib', 'typing', 'dataclasses', 'enum', 'hashlib', 'base64', 'random', 'decimal', 'fractions', 'heapq', 'bisect', 'copy', 'pprint',
  'io', 'glob', 'fnmatch', 'difflib', 'unicodedata', 'zlib', 'struct', 'shutil', 'argparse', 'os']);
const PYTHON_FROM = new Set([...PYTHON_MODULES].filter((name) => name !== 'os' && name !== 'sys' && name !== 'shutil'));
const OS_SAFE = 'path|getcwd|listdir|environ|getenv|sep|linesep|walk|scandir|stat|name|cpu_count|getpid|makedirs|mkdir|remove|unlink|rename|replace|rmdir|curdir|pardir|fspath';
const SYS_SAFE = 'argv|stdout|stderr|stdin|exit|version|version_info|platform|maxsize|path|byteorder|float_info|getsizeof';
const DENIED_IMPORTS = new Set(['os', 'sys', 'modules', 'subprocess', 'pty', 'ctypes', 'importlib', 'runpy', 'code', 'codeop', 'pdb', 'builtins', 'posix', 'nt',
  'signal', 'socket', 'asyncio', 'multiprocessing', 'threading', 'platform', 'shlex', 'cmd', 'pickle', 'marshal', 'shelve', 'webbrowser', 'timeit', 'trace',
  'imp', 'sysconfig', 'site', 'select', 'selectors', 'mmap', 'fcntl', 'resource', 'pwd', 'grp', 'termios', 'tty', 'pkgutil', 'zipimport', 'inspect', 'types']);
const PYTHON_IMPORT_LINE = new RegExp(String.raw`^[ \t]*import[ \t]+(${LIST(MODULE)})[ \t]*$`);
const PYTHON_FROM_LINE = new RegExp(String.raw`^[ \t]*from[ \t]+(${MODULE})[ \t]+import[ \t]+(${LIST(NAME)})[ \t]*$`);
const FRAME_NAME = String.raw`\b(?:gi|cr|ag|tb|f|co)_\w+`;
const PYTHON_NAMES = new RegExp(String.raw`\b(?:getattr|setattr|delattr|vars|globals|locals|eval|exec|compile|breakpoint|attrgetter|methodcaller|help|currentframe|_getframe|get_field|get_value|vformat|get_type_hints|get_annotations|ForwardRef|evaluate|eval_type|_eval_type|TypeAliasType)\b|\._|\b__(?!(?:name|main|file|doc|version)__)\w+__|${FRAME_NAME}`);
const DENIED_NAMES = [...DENIED_IMPORTS].filter((name) => name !== 'os' && name !== 'sys' && name !== 'platform').join('|');
const PYTHON_ATTRIBUTES = new RegExp(String.raw`\.\s*(?:os|sys)\b|\b(?:system|popen|exec\w*|spawn\w*|posix_spawn\w*|startfile|fork\w*|modules|${DENIED_NAMES})\b`);
const OS_USE = new RegExp(String.raw`\bos\b(?!\.(?:${OS_SAFE})\b)`);
const SYS_USE = new RegExp(String.raw`\bsys\b(?!\.(?:${SYS_SAFE})\b)`);
const root = (name) => name.split('.')[0];
const importedNames = (list) => list.split(',').map((item) => item.trim().split(/[ \t]+as[ \t]+/));

function pythonStatement(line) {
  const plain = PYTHON_IMPORT_LINE.exec(line);
  if (plain) return importedNames(plain[1]).every(([module, alias]) => PYTHON_MODULES.has(root(module)) && !(root(module) === 'os' && alias) && !(root(module) === 'sys' && alias));
  const from = PYTHON_FROM_LINE.exec(line);
  if (!from) return false;
  const [, module, list] = from;
  const names = importedNames(list).map(([name]) => name);
  if (names.some((name) => DENIED_IMPORTS.has(name) || name.startsWith('_'))) return false;
  if (module === 'os') return names.every((name) => new RegExp(`^(?:${OS_SAFE})$`).test(name));
  if (module === 'sys') return names.every((name) => new RegExp(`^(?:${SYS_SAFE})$`).test(name));
  return PYTHON_FROM.has(root(module));
}

const hasUnsafeEscape = (code) => /\\/.test(code.replace(SAFE_ESCAPE, ''));

function pythonInert(code) {
  if (NON_ASCII.test(code) || CONTINUATION.test(code) || hasUnsafeEscape(code)) return false;
  const lines = code.split(/\r?\n/);
  if (!lines.filter((line) => IMPORT_WORD.test(line)).every(pythonStatement)) return false;
  const rest = lines.filter((line) => !IMPORT_WORD.test(line)).join('\n');
  return !PYTHON_NAMES.test(code) && !PYTHON_ATTRIBUTES.test(rest) && !OS_USE.test(rest) && !SYS_USE.test(rest) && bracketsSafe(code, PYTHON_KEY);
}

const NODE_MODULES = new Set(['fs', 'path', 'util', 'os', 'url', 'crypto', 'assert', 'readline', 'zlib', 'buffer', 'string_decoder', 'events', 'stream',
  'querystring', 'perf_hooks', 'fs/promises', 'path/posix', 'path/win32']);
const NODE_NAMES = /\b(?:eval|Function|constructor|prototype|__proto__|globalThis|global|this|arguments|Reflect|Proxy|mainModule|binding|dlopen|child_process|exec|execSync|spawn|getPrototypeOf|setPrototypeOf|getOwnPropertyDescriptors?|getOwnPropertyNames|getOwnPropertySymbols|defineProperty|defineProperties|__defineGetter__|__defineSetter__|__lookupGetter__|__lookupSetter__)\b|\._\w|\bimport\s*\(|\bprocess\b(?!\.(?:argv|env|cwd|stdout|stderr|stdin|exit|exitCode|platform|version|versions|hrtime|nextTick|memoryUsage|uptime|pid|arch|title)\b)/;
const SAFE_ESCAPE = /\\[ntr\\'"/.dDsSwWbB()[\]{}*+?^$|-]/g;
const NODE_REQUIRE_CALL = /\brequire\s*\(\s*(['"])([^'"`\\$]*)\1\s*\)/g;
const NODE_IMPORT_LINE = /^[ \t]*import[ \t]+(?:[\w*${},\t ]+[ \t]+from[ \t]+)?(['"])([^'"`\\$]*)\1[ \t]*;?[ \t]*$/;
const LITERAL = String.raw`(?:-?\d+(?:\.\d+)?|'[\w .:/-]*'|"[\w .:/-]*")`;
const LITERAL_LIST = String.raw`${LITERAL}(?:\s*,\s*${LITERAL})*\s*,?`;
const SLICE = String.raw`-?\d*\s*:\s*-?\d*(?:\s*:\s*-?\d*)?`;
const NODE_KEY = new RegExp(String.raw`^\s*(?:${LITERAL_LIST})?\s*$`);
const PYTHON_KEY = new RegExp(String.raw`^\s*(?:${LITERAL_LIST}|${SLICE})?\s*$`);
const INNERMOST_BRACKET = /\[([^[\]]*)\]/;

/** True when every bracket pair, innermost first, holds only number or plain-string literals (a subscript, a slice or a literal list); any other bracket, whatever precedes it, is a computed key or an unread form. */
function bracketsSafe(code, key) {
  let text = code;
  for (let guard = text.length; guard >= 0; guard--) {
    const found = INNERMOST_BRACKET.exec(text);
    if (!found) return !/[[\]]/.test(text);
    if (!key.test(found[1])) return false;
    text = `${text.slice(0, found.index)} 0 ${text.slice(found.index + found[0].length)}`;
  }
  return false;
}

function nodeImportsSafe(code) {
  const lines = code.split(/\r?\n/);
  if (!lines.filter((line) => IMPORT_WORD.test(line)).every((line) => { const m = NODE_IMPORT_LINE.exec(line); return m && NODE_MODULES.has(m[2].replace(/^node:/, '')); })) return false;
  const rest = lines.filter((line) => !IMPORT_WORD.test(line)).join('\n');
  const required = [...rest.matchAll(NODE_REQUIRE_CALL)];
  const requireWords = [...rest.matchAll(/\brequire\b/g)].length;
  return requireWords === required.length && required.every((m) => NODE_MODULES.has(m[2].replace(/^node:/, '')));
}

function nodeInert(code) {
  if (NON_ASCII.test(code) || CONTINUATION.test(code) || hasUnsafeEscape(code)) return false;
  if (NODE_NAMES.test(code)) return false;
  return bracketsSafe(code, NODE_KEY) && nodeImportsSafe(code);
}

export function provenInert(code, kind = 'any') {
  const text = String(code);
  if (kind === 'python') return pythonInert(text);
  if (kind === 'node') return nodeInert(text);
  return pythonInert(text) && nodeInert(text);
}
