// shell-capable-code.mjs — the one test for interpreter code that can reach a shell or load code by a computed name.
//   SHELL_CAPABLE.test(code) -> true when `node`/`python` code (an inline flag's code, a heredoc body) calls child_process, exec, spawn,
//   system, popen, eval, import(), a non-literal require(), subprocess, os.system and kin, __import__, importlib, getattr or sets
//   `shell: true`. Such code is judged as shell text, never as a language whose words are no commands.

export const SHELL_CAPABLE = /child_process|\b(?:exec|execSync|execFile|execFileSync|spawn|spawnSync|fork|system|popen|eval|Function)\s*\(|\bimport\s*\(|\brequire\s*\(\s*[^'"\s)]|subprocess|\bos\.(?:system|popen|exec\w*|spawn\w*)|__import__|importlib|getattr\s*\(|\bshell\s*[:=]\s*true|\$`/i;
