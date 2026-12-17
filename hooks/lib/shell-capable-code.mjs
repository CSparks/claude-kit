// shell-capable-code.mjs — the tests for interpreter code that can reach a shell or load code by a computed name.
//   SHELL_CAPABLE.test(code) -> true when `node`/`python` code calls child_process, exec, spawn, system, popen, eval, import(), a
//   require( whose whole argument is not one string literal, subprocess, os.system and kin (also imported by name: `from os import
//   system`), posix_spawn, pty, ctypes, multiprocessing, `os.__dict__`, `vars(os)`, sys.modules, __import__, importlib, getattr, or
//   sets `shell: true`. An import( or require( whose whole argument is one plain string literal loads a named module and is no
//   such call. Such code is judged as shell text, never as a language whose words are no commands.
//   SHELL_CAPABLE is a denylist and only ever adds a judgement; a body is cut from the scanned line only when provenInert
//   (inert-code-body.mjs) holds as well.

const CALLS = 'exec|execSync|execFile|execFileSync|spawn|spawnSync|fork|system|popen|eval|Function';
const OS_RUNNERS = String.raw`(?:system|popen|startfile|exec\w*|spawn\w*|posix_spawn\w*)`;

export const SHELL_CAPABLE = new RegExp([
  'child_process',
  String.raw`\b(?:${CALLS})\s*\(`,
  String.raw`\brequire\b(?!\s*\(\s*(['"])[^'"\`\\$]*\1\s*\))`,
  String.raw`\bimport\s*\((?!\s*(['"])[^'"\`\\$]*\2\s*\))`,
  'subprocess|__import__|importlib|getattr\\s*\\(|\\bpty\\b|ctypes|multiprocessing|posix_spawn|asyncio\\.create_subprocess',
  String.raw`\bos\.(?:${OS_RUNNERS}|__dict__)`,
  String.raw`\bfrom\s+os\s+import\b[^\n;]*\b${OS_RUNNERS}`,
  String.raw`\bvars\s*\(\s*os\b|\bsys\.modules\b`,
  String.raw`\bshell\s*[:=]\s*true`,
  '\\$`',
].join('|'), 'i');
