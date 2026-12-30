//! The kit's web page and the answers it asks for, on one port of this machine. Reads come from the work-item database, which
//! whoever runs this keeps level; writes go through the code of the `t` verbs. A slow answer holds up its own connection only.

mod commit;
mod detail;
mod files;
mod guard;
mod mentions;
mod newest;
mod projects;
mod questions;
mod reply;
mod request;
pub mod resident;
mod routes;
mod server;
mod stream;
mod tickets;
mod title;
mod waiting;
mod writes;

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hook_reply_rules::asked_store::asked_dir;
use kit_base::identity::resolve_user;
use kit_base::Env;
use kit_store::command::Call;
use kit_store::registry::{read_registry, registry_path};

use newest::Newest;
use projects::Project;
use reply::{Fault, Reply};
use server::Counted;

/// The port the page has when none is named.
pub const PORT: u16 = 4319;
/// What a server of the kit's page calls itself at `/api/resident`, this one and its JavaScript form.
pub const SERVICE: &str = "claude-kit-web";
/// Where the page also stands while the development server of its JavaScript form shows it.
const PAGE_ORIGINS: [&str; 2] = ["http://localhost:5173", "http://127.0.0.1:5173"];

const WAKE_TIME: Duration = Duration::from_secs(1);
/// Above the time a client has to send its request and to take its answer, with room for the write between them.
const LEAVE_TIME: Duration = Duration::from_secs(30);
const LEAVE_LOOK: Duration = Duration::from_millis(20);

/// What a web page is served with.
pub struct Settings {
    pub env: Env,
    pub kit_root: String,
    /// The folder of the built page; none leaves only the answers.
    pub page: Option<String>,
    /// When this process began, as an ISO time.
    pub started_at: String,
}

pub struct Web {
    settings: Settings,
    port: u16,
    leaving: AtomicBool,
    /// The requests that run, and the thread that takes them.
    open: Arc<AtomicUsize>,
    last_asked: Mutex<Instant>,
    /// The database has read the stores at least once.
    is_filled: AtomicBool,
    questions: questions::Held,
    projects: Arc<Newest<Arc<Vec<Project>>>>,
    /// By address, those that take a file of every project.
    answers: Arc<Newest<Result<Reply, Fault>>>,
    remotes: detail::Remotes,
    commits: Arc<commit::Commits>,
}

impl Web {
    /// Serves on `listener`, which stands on 127.0.0.1, until the process ends.
    pub fn start(settings: Settings, listener: TcpListener) -> std::io::Result<Arc<Web>> {
        let web = Arc::new(Web {
            port: listener.local_addr()?.port(),
            leaving: AtomicBool::new(false),
            open: Arc::default(),
            last_asked: Mutex::new(Instant::now()),
            is_filled: AtomicBool::new(false),
            questions: questions::Held::default(),
            projects: Arc::default(),
            answers: Arc::default(),
            remotes: detail::Remotes::default(),
            commits: commit::Commits::new(&settings.env),
            settings,
        });
        let (own, accepting) = (Arc::clone(&web), Counted::one_of(&web.open));
        std::thread::Builder::new().name("web".into()).spawn(move || {
            let _accepting = accepting;
            own.accept(&listener);
        })?;
        Ok(web)
    }

    /// How long ago a page last asked for something.
    pub fn quiet_for(&self) -> Duration {
        self.last_asked.lock().unwrap_or_else(PoisonError::into_inner).elapsed()
    }

    /// Takes no further request, gives the port back, ends the open streams, lets the requests that still run end and commits
    /// what waits for its commit. What a request writes after [`LEAVE_TIME`] is committed with that request.
    pub fn leave(&self) {
        let started = Instant::now();
        self.leaving.store(true, Ordering::SeqCst);
        // The accepting thread waits for a connection: this one shows it that it is to end.
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), WAKE_TIME);
        while self.open.load(Ordering::SeqCst) > 0 && started.elapsed() < LEAVE_TIME {
            std::thread::sleep(LEAVE_LOOK);
        }
        self.commits.end();
    }

    fn touch(&self) {
        *self.last_asked.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    /// The environment of one request: what a read notes stays with it.
    fn env(&self) -> Env {
        self.settings.env.for_event()
    }

    /// Every project with its settings as they are now, or as they last were while a folder is slow to answer.
    fn projects(&self) -> Arc<Vec<Project>> {
        let env = self.settings.env.clone();
        self.projects.get("", move || Arc::new(Project::all(&env)))
    }

    fn asked(&self) -> String {
        asked_dir(&self.settings.env)
    }

    fn call(&self, env: &Env) -> Call {
        let root = &self.settings.kit_root;
        Call::new(Vec::new(), root.clone(), env.clone(), root.clone(), now_ms())
    }

    /// The name of whoever reads the page.
    fn viewer(&self) -> String {
        let env = &self.settings.env;
        resolve_user(env, read_registry(&registry_path(env)).user.as_str())
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}
