//! The page's port while another program has it. The kit's own old server (`node <kit>/server/index.mjs`) is retired, and only
//! when the system, its command line and its own answer agree on what it is. Every other program is left alone and named in
//! the note `asked_page::wait_file`, which the session start and `--times` show.

use std::time::{Duration, Instant};

use hook_reply_rules::asked_page::{wait_file, PageWait};
use kit_base::jspath::{self, Style};
use kit_base::runtime_path::is_sealed_copy_name;
use kit_base::{jsjson, local_files, process_end, whole_write, Env};
use kit_store::kit_checkout::is_kit_checkout;
use kit_web::resident::Resident as Page;
use kit_web::SERVICE;
use serde_json::Value;

use crate::door::program::{holder, program, Program};
use crate::http;

const OLD_SERVER: &str = "/server/index.mjs";
const NODE: [&str; 2] = ["node", "node.exe"];
const ANSWER_TIME: Duration = Duration::from_millis(500);
/// Set for a service that is not the machine's own. It may touch only a port that was named for it.
const APART: [&str; 2] = ["CLAUDE_KIT_UNDER_TEST", "CLAUDE_KIT_HOOK_SERVICE_DIR"];

#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// A service that is replaced gives the port back within this time.
    pub handover: Duration,
    /// Between two looks at the program that has the port.
    pub again: Duration,
    /// A server of a published copy looks each minute whether another copy is in use, and ends by itself.
    pub by_itself: Duration,
    /// From the request to end until it is ended.
    pub asked: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        let seconds = Duration::from_secs;
        Waits { handover: seconds(5), again: seconds(5), by_itself: seconds(90), asked: seconds(10) }
    }
}

/// The process of an old server and how far its retirement is.
struct Retired {
    pid: u32,
    started: u64,
    since: Instant,
    asked: Option<Instant>,
    is_ended: bool,
}

pub struct PagePort {
    page: Page,
    env: Env,
    waits: Waits,
    refused: Option<Instant>,
    judged: Option<Instant>,
    retired: Option<Retired>,
    noted: Option<PageWait>,
}

/// The kit folder of an old server's command line, `None` for any other line.
fn folder_of(line: &str) -> Option<String> {
    let line = line.replace('\\', "/").replace('"', "");
    let folder = line.trim().strip_suffix(OLD_SERVER)?;
    NODE.iter().find_map(|node| {
        let (before, folder) = folder.split_once(&format!("{node} "))?;
        (before.is_empty() || before.ends_with('/')).then(|| folder.trim().to_string())
    })
}

fn is_same_folder(one: &str, other: &str) -> bool {
    let real = |path: &str| local_files::real(path).map(|path| if cfg!(windows) { path.to_lowercase() } else { path });
    real(one).is_some_and(|one| real(other) == Some(one))
}

/// The kit folder of the old server that `program` is, `None` when one of its proofs is missing.
fn old_server(program: &Program, port: u16) -> Option<String> {
    let name = jspath::basename(Style::native(), &program.path).to_lowercase();
    if !program.is_of_this_user || !NODE.contains(&name.as_str()) {
        return None;
    }
    let is_kit = |folder: &String| local_files::stays_local(folder) && is_kit_checkout(folder.as_ref());
    let folder = folder_of(&kit_base::command_lines::of(program.pid)?).filter(is_kit)?;
    let (status, text) = http::send(port, "GET", "/api/resident", &[], "", ANSWER_TIME).ok()?;
    let answer = jsjson::parse(&text).ok().filter(|_| status == 200)?;
    let said = answer.get("data")?;
    let is_it = said.get("service").and_then(Value::as_str) == Some(SERVICE)
        && said.get("pid").and_then(Value::as_u64) == Some(program.pid.into())
        && said.get("root").and_then(Value::as_str).is_some_and(|root| is_same_folder(root, &folder));
    is_it.then_some(folder)
}

fn may_judge(env: &Env) -> bool {
    env.non_empty("KIT_SERVER_PORT").is_some() || APART.iter().all(|name| env.non_empty(name).is_none())
}

/// The line of the service's state while its page waits for the port, `None` when the service that wrote it is gone.
pub fn waiting(env: &Env) -> Option<String> {
    PageWait::read(env).filter(|wait| program(wait.by).is_some()).map(|wait| wait.line())
}

fn has_port(port: u16, pid: u32, started: u64) -> bool {
    holder(port).is_some_and(|now| (now.pid, now.started) == (pid, started))
}

impl PagePort {
    pub fn of(env: &Env, kit_root: &str) -> Option<PagePort> {
        PagePort::with(env, kit_root, Waits::default())
    }

    pub fn with(env: &Env, kit_root: &str, waits: Waits) -> Option<PagePort> {
        let page = Page::of(env, kit_root)?;
        Some(PagePort { page, env: env.clone(), waits, refused: None, judged: None, retired: None, noted: None })
    }

    pub fn quiet_for(&self) -> Option<Duration> {
        self.page.quiet_for()
    }

    /// Takes the port, or does the next step towards it. It never waits.
    pub fn look(&mut self) {
        if self.page.look() {
            self.refused = None;
            return self.note(None);
        }
        let now = Instant::now();
        let refused = *self.refused.get_or_insert(now);
        let is_early = now - refused < self.waits.handover || self.judged.is_some_and(|judged| now - judged < self.waits.again);
        if is_early || !may_judge(&self.env) {
            return;
        }
        self.judged = Some(now);
        // The next look takes a port that nobody has any more.
        let Some(program) = holder(self.page.port()) else { return };
        let why = match old_server(&program, self.page.port()) {
            Some(folder) => self.retire(&program, &folder, now),
            None => "it is not the kit's own old server, so it is left alone",
        };
        let name = jspath::basename(Style::native(), &program.path).to_string();
        self.note(Some(PageWait { port: self.page.port(), program: name, pid: program.pid, why: why.into(), by: std::process::id() }));
    }

    fn retire(&mut self, program: &Program, folder: &str, now: Instant) -> &'static str {
        let (port, waits, pid, started) = (self.page.port(), self.waits, program.pid, program.started);
        let known = self.retired.take().filter(|known| (known.pid, known.started) == (pid, started));
        let known = self.retired.insert(known.unwrap_or(Retired { pid, started, since: now, asked: None, is_ended: false }));
        if known.is_ended {
            return "it is the kit's own old server and could not be ended";
        }
        if is_sealed_copy_name(jspath::basename(Style::native(), folder)) && now - known.since < waits.by_itself {
            return "it is the kit's own old server, which ends by itself";
        }
        let Some(asked) = known.asked else {
            known.asked = Some(now);
            if process_end::ask(pid) {
                return "it is the kit's own old server and was asked to end";
            }
            return self.end(pid, started, port);
        };
        if now - asked < waits.asked {
            return "it is the kit's own old server and was asked to end";
        }
        self.end(pid, started, port)
    }

    fn end(&mut self, pid: u32, started: u64, port: u16) -> &'static str {
        if let Some(known) = &mut self.retired {
            known.is_ended = true;
        }
        if process_end::end_if(pid, || has_port(port, pid, started)) {
            "it was the kit's own old server and is ended"
        } else {
            "it is the kit's own old server and could not be ended"
        }
    }

    fn note(&mut self, wait: Option<PageWait>) {
        if self.noted == wait {
            return;
        }
        let file = wait_file(&self.env);
        match &wait {
            // Without the note the port is still tried.
            Some(wait) => {
                let text = serde_json::to_string(wait).unwrap_or_default();
                let _ = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| whole_write::write(&file, text));
            }
            None if PageWait::read(&self.env).is_some_and(|wait| wait.by == std::process::id()) => {
                let _ = std::fs::remove_file(&file);
            }
            None => {}
        }
        self.noted = wait;
    }

    pub fn leave(mut self) {
        self.note(None);
        self.page.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_of_a_test_judges_only_a_port_that_was_named_for_it() {
        for name in APART {
            let mut env = Env::default();
            assert!(may_judge(&env));
            env.set(name, "1");
            assert!(!may_judge(&env), "{name}");
            env.set("KIT_SERVER_PORT", "1");
            assert!(may_judge(&env), "{name}");
        }
    }

    #[test]
    fn only_the_whole_line_of_an_old_server_names_a_folder() {
        for (line, folder) in [
            (r#""node" D:\dev\claude-kit\server\index.mjs"#, Some("D:/dev/claude-kit")),
            (r#""C:\Program Files\nodejs\node.exe" "D:\my kit\server\index.mjs""#, Some("D:/my kit")),
            ("/usr/bin/node /home/a/kit/server/index.mjs", Some("/home/a/kit")),
            ("node /home/a/kit/server/index.mjs --port 1", None),
            ("node /home/a/kit/server/backend.mjs", None),
            ("notnode /home/a/kit/server/index.mjs", None),
            ("vim /home/a/kit/server/index.mjs", None),
        ] {
            assert_eq!(folder_of(line).as_deref(), folder, "{line}");
        }
    }
}
