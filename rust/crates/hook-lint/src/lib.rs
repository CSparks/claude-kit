//! PostToolUse (Write|Edit): the linter of the edited file's language (hooks/lint.mjs). Warnings and a gap log, never
//! a refusal. It matters only for the languages below and leaves first for any other file.
//!
//! One linter runs for one edit, on that file alone. Where the JavaScript ran two or three (`ruff format`, `go vet
//! ./...`, golangci-lint, prettier after eslint, clang-tidy after clang-format), only the first runs. Programs are found
//! by reading PATH, so finding one starts nothing. The budget is that one program: a linter cannot answer from files.

mod edition;

use std::path::Path;

use hook_core::{Answer, Budget, Call, Check, Verdict};
use hook_edit_rules::legacy::under_legacy;
use hook_edit_rules::tools::{find, node_script};
use kit_base::exec::run;
use kit_base::jspath::{self, Style};
use kit_base::paths;
use kit_store::config::legacy_dir;
use kit_store::exclusions::path_excluded;
use kit_store::maintenance_log::log_gap;

pub use edition::rust_edition;

pub const CHECK: &dyn Check = &Lint;

const HEAD_LINT: usize = 40;
const HEAD_FMT: usize = 10;
const LINTED: [&str; 16] = ["py", "rs", "go", "ts", "tsx", "js", "jsx", "mjs", "cjs", "c", "cc", "cpp", "cxx", "h", "hpp", "hxx"];
const DOCKER: [&str; 4] = ["Dockerfile", "docker-compose.yml", "docker-compose.yaml", ".devcontainer"];

pub struct Lint;

impl Check for Lint {
    fn name(&self) -> &'static str {
        "lint"
    }

    fn check_id(&self) -> &'static str {
        "lint"
    }

    fn budget(&self) -> Budget {
        Budget { ms: 5000, starts: 1 }
    }

    fn run(&self, call: &Call) -> Verdict {
        let file = call.payload.file_path();
        // Classified by the file the path leads to.
        let abs = jspath::resolve(Style::native(), &call.cwd, &[file]);
        let norm = abs.replace('\\', "/");
        let ext = paths::file_ext(&norm);
        if file.is_empty() || !(LINTED.contains(&ext.as_str()) || ext == "sql") || paths::is_vendored(&norm) || paths::is_lockfile(&norm) {
            return Ok(Answer::pass());
        }
        if !Path::new(&abs).exists() {
            return Ok(Answer::pass());
        }
        let root = paths::project_root(&jspath::dirname(Style::native(), &abs));
        if path_excluded(&root, "lint", &abs) || under_legacy(&root, &legacy_dir(&root), &abs, &call.env) {
            return Ok(Answer::pass());
        }
        let mut lint = Run { call, file: &abs, root, said: String::new() };
        lint.by_language(&ext);
        Ok(Answer::pass().note(&lint.said))
    }
}

struct Run<'a> {
    call: &'a Call,
    file: &'a str,
    root: String,
    said: String,
}

impl Run<'_> {
    fn in_root(&self, relative: &str) -> String {
        jspath::join(Style::native(), &[&self.root, relative])
    }

    fn has(&self, relative: &str) -> bool {
        Path::new(&self.in_root(relative)).exists()
    }

    fn warn(&mut self, text: &str) {
        self.said.push_str(&format!("WARN [lint] {text}\n"));
    }

    fn head(&mut self, output: &str, lines: usize) {
        for line in output.split('\n').filter(|line| !line.is_empty()).take(lines) {
            self.said.push_str(&format!("  {line}\n"));
        }
    }

    fn emit(&mut self, program: &str, args: &[&str], lines: usize) {
        let output = run(program, args, &self.root, &self.call.env);
        self.head(&output, lines);
    }

    /// The gap is logged once; the warning stops where the project says its tooling is as it wants it.
    fn missing(&mut self, tool: &str, hint: &str) {
        log_gap(&self.call.env, "missing-tool", &self.root, &format!("{tool} not available ({hint})"), self.call.clock.now_ms);
        if !self.has(".claude-tooling-ok") {
            self.warn(&format!("{tool} not available. {hint}"));
            let marker = self.in_root(".claude-tooling-ok");
            self.warn(&format!("(silence for this project: create {marker})"));
        }
    }

    fn venv(&self, tool: &str) -> Option<String> {
        [".venv", "venv"]
            .iter()
            .flat_map(|base| [format!("{base}/Scripts/{tool}.exe"), format!("{base}/bin/{tool}")])
            .map(|relative| self.in_root(&relative))
            .find(|path| Path::new(path).exists())
    }

    fn hint<'h>(&self, dockerized: &'h str, otherwise: &'h str) -> &'h str {
        if DOCKER.iter().any(|name| self.has(name)) { dockerized } else { otherwise }
    }

    fn by_language(&mut self, ext: &str) {
        let env = &self.call.env;
        let file = self.file;
        match ext {
            "py" => match self.venv("ruff").or_else(|| find("ruff", env)) {
                Some(ruff) => self.emit(&ruff, &["check", file], HEAD_LINT),
                None => self.missing("ruff", self.hint("Dockerized — configure ruff in the image", "install in venv: pip install ruff")),
            },
            "rs" => match find("rustfmt", env) {
                Some(rustfmt) => self.emit(&rustfmt, &["--check", "--edition", &rust_edition(file), file], HEAD_LINT),
                None => self.missing("rustfmt", self.hint("Dockerized — configure rustfmt in the image", "install Rust via rustup, then: rustup component add rustfmt")),
            },
            "go" => match find("gofmt", env) {
                Some(gofmt) => {
                    if !run(&gofmt, &["-l", file], &self.root, env).trim().is_empty() {
                        self.warn(&format!("gofmt: {file} is not formatted. Run: gofmt -w {file}"));
                    }
                }
                None => self.missing("gofmt", "install Go"),
            },
            "sql" => match find("sqlfluff", env) {
                Some(sqlfluff) => {
                    let mut args = vec!["lint"];
                    if !self.has(".sqlfluff") {
                        args.extend(["--dialect", "ansi"]);
                    }
                    args.push(file);
                    self.emit(&sqlfluff, &args, HEAD_LINT);
                }
                None => self.missing("sqlfluff", "install globally: pipx install sqlfluff"),
            },
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => self.script(),
            _ => self.c_family(),
        }
    }

    fn script(&mut self) {
        let file = self.file;
        if !self.has("package.json") {
            self.warn(&format!("No package.json near {file} — skipping JS/TS lint."));
            return;
        }
        if let Some(eslint) = node_script("eslint", &self.root, &self.call.env) {
            self.emit("node", &[&eslint, file], HEAD_LINT);
            return;
        }
        self.missing("eslint", "install in project: npm i -D eslint (or .claude-tooling-ok to silence)");
        if let Some(prettier) = node_script("prettier", &self.root, &self.call.env) {
            self.emit("node", &[&prettier, "--check", file], HEAD_LINT);
        }
    }

    fn c_family(&mut self) {
        let env = &self.call.env;
        let file = self.file;
        if let Some(format) = find("clang-format", env) {
            self.emit(&format, &["--dry-run", "--Werror", file], HEAD_FMT);
            return;
        }
        self.missing("clang-format", "install LLVM");
        let Some(tidy) = find("clang-tidy", env) else {
            self.missing("clang-tidy", "install LLVM");
            return;
        };
        if self.has("compile_commands.json") || self.has("build/compile_commands.json") {
            let root = self.root.clone();
            self.emit(&tidy, &[file, "-p", &root], HEAD_LINT);
        } else {
            log_gap(env, "missing-tool", file, "clang-tidy present but no compile_commands.json (-DCMAKE_EXPORT_COMPILE_COMMANDS=ON)", self.call.clock.now_ms);
        }
    }
}
