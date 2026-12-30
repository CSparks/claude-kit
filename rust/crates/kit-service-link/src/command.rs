//! A command line answered by the service: `POST /command/<name>` takes `{ args, cwd, env }`, all of the caller's variables,
//! and gives `{ stdout, stderr, code }`, or `{ handed_over: true }` when the command's JavaScript has to answer. Any status but
//! 200 means that nothing ran.

use std::time::Duration;

use kit_base::jspath;
use kit_base::{jstext, Env};
use kit_store::command::{Answer, Call};
use serde_json::{json, Map, Value};

use crate::http::{self, TOKEN_HEADER};
use crate::lease::Place;
use crate::proof::{self, NONCE_HEADER};

pub const COMMAND: &str = "/command/";
/// Keeps the build output of every drive within its limits.
pub const SWEEP: &str = "build-sweep";
/// What a `builds` line does in a program of its own: it starts, ends or waits for another program, longer than a request
/// may keep the service.
const OWN_PROGRAM: [&str; 4] = ["--run", "--worker", "--wait", "--cancel"];
const OK: u16 = 200;
/// The caller answers its line itself when the service does not show itself in this time.
const HEALTH_WAIT: Duration = Duration::from_millis(1500);
/// After this a question is answered again by its caller.
const QUESTION_WAIT: Duration = Duration::from_secs(40);
/// Shorter than the time a shell call has: what became of a change is said while its caller still listens.
const CHANGE_WAIT: Duration = Duration::from_secs(150);

/// Whether the service answers this command line.
pub fn is_served(name: &str, args: &[String]) -> bool {
    match name {
        "q" | "t" | "cap" | "code-graph" => true,
        "builds" => !args.iter().any(|arg| OWN_PROGRAM.contains(&arg.split('=').next().unwrap_or(arg))),
        // The lines of a build shim, which waits for no receipt.
        SWEEP => args.first().is_some_and(|arg| arg == "--after-build" || arg == "--check") && !args.iter().any(|arg| arg == "--json"),
        _ => false,
    }
}

/// Whether a command may run twice. Two sweeps at once are one: the second finds the first at work.
fn only_asks(name: &str) -> bool {
    matches!(name, "q" | "builds" | "code-graph" | SWEEP)
}

/// What became of a line a service was to answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Served {
    Answered(Answer),
    /// The command's JavaScript has to answer. Nothing ran.
    HandedOver,
    /// Nothing ran, or it may run again.
    Not,
    /// The service took a change, and no answer came: why.
    Lost(String),
}

/// The request's body.
fn asked(call: &Call) -> String {
    let env: Map<String, Value> = call.env.iter().map(|(name, value)| (name.to_string(), value.into())).collect();
    jstext::to_json(&json!({ "args": call.args, "cwd": call.cwd, "env": env }))
}

/// The call of a request, at the service of `kit_root`.
pub fn call_of(body: &str, kit_root: &str, now_ms: i64) -> Result<Call, String> {
    let request: Value = serde_json::from_str(body).map_err(|why| why.to_string())?;
    let args = request["args"].as_array().ok_or("it holds no words")?;
    let args = args.iter().map(|arg| arg.as_str().map(str::to_string)).collect::<Option<Vec<_>>>().ok_or("a word is no text")?;
    let cwd = request["cwd"].as_str().filter(|cwd| jspath::is_absolute(jspath::Style::native(), cwd)).ok_or("it names no working directory")?;
    let sent = request["env"].as_object().ok_or("it holds no variables")?;
    let mut env = Env::default();
    sent.iter().filter_map(|(name, value)| Some((name, value.as_str()?))).for_each(|(name, value)| env.set(name, value));
    Ok(Call::new(args, cwd.to_string(), env, kit_root.to_string(), now_ms))
}

/// The body of the answer.
pub fn told(answer: Option<&Answer>) -> Value {
    answer.map_or_else(|| json!({ "handed_over": true }), |answer| json!({ "stdout": answer.stdout, "stderr": answer.stderr, "code": answer.code }))
}

fn heard(body: &Value) -> Option<Served> {
    if body["handed_over"] == true {
        return Some(Served::HandedOver);
    }
    let text = |key: &str| body[key].as_str().map(str::to_string);
    let code = i32::try_from(body["code"].as_i64()?).ok()?;
    Some(Served::Answered(Answer { stdout: text("stdout")?, stderr: text("stderr")?, code }))
}

/// Has the service of the caller's own kit folder answer a line. A line it may have begun is not begun again when it changes
/// something.
pub fn ask(name: &str, call: &Call) -> Served {
    ask_within(name, call, if only_asks(name) { QUESTION_WAIT } else { CHANGE_WAIT })
}

fn ask_within(name: &str, call: &Call, wait: Duration) -> Served {
    let Some(root) = jspath::realpath(&call.kit_root) else { return Served::Not };
    let place = Place::of_session(&call.env, &root);
    let lease = place.read().filter(|lease| lease.root == root && is_served(name, &call.args) && !place.is_off() && lease.answers_within(HEALTH_WAIT));
    let (Some(lease), Ok(nonce)) = (lease, proof::random()) else { return Served::Not };
    let headers = [(NONCE_HEADER, nonce.as_str()), (TOKEN_HEADER, lease.token.as_str())];
    let Ok(sent) = http::request(lease.port, "POST", &format!("{COMMAND}{name}"), &headers, &asked(call), HEALTH_WAIT) else {
        return Served::Not;
    };
    let why = match sent.answer(wait) {
        Ok((OK, text)) => match proof::open(&lease.token, &nonce, &text).as_ref().and_then(heard) {
            Some(served) => return served,
            None => "its answer could not be read".to_string(),
        },
        Ok(_) => return Served::Not,
        Err(why) if matches!(why.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => format!("none came in {} s", wait.as_secs()),
        Err(why) => why.to_string(),
    };
    if only_asks(name) { Served::Not } else { Served::Lost(why) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Connection;
    use crate::lease::{Lease, DIR_ENV};
    use hook_core::testing::TempDir;
    use std::net::TcpListener;
    use std::thread;
    use std::time::Instant;

    const TOKEN: &str = "a-token";
    const SOON: Duration = Duration::from_millis(300);

    /// What the stand-in for the service does with a command it has read.
    #[derive(Clone, Copy)]
    enum Then {
        Reply(u16, &'static str),
        /// Proved with another token.
        Forge,
        Leave,
        Keep,
    }

    struct Stand {
        dir: TempDir,
        place: Place,
        lease: Lease,
    }

    fn stand(then: Then) -> Stand {
        let dir = TempDir::new("command");
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let root = jspath::realpath(&dir.path(".")).unwrap();
        let place = Place::of(&Env::from_pairs([(DIR_ENV, dir.path("service").as_str())]));
        place.create().unwrap();
        let lease = Lease { pid: 7, port: listener.local_addr().unwrap().port(), token: TOKEN.into(), root };
        place.write(&lease, Duration::ZERO).unwrap();
        thread::spawn(move || {
            let mut kept = Vec::new();
            for stream in listener.incoming().flatten() {
                let mut connection = Connection::new(stream, Instant::now() + SOON * 10);
                let Ok(head) = connection.head() else { continue };
                let prove = |token: &str, json: &str| proof::proved(token, head.header(NONCE_HEADER), json);
                if head.path == "/health" {
                    let _ = connection.reply(OK, &prove(TOKEN, "{\"pid\":7}"));
                    continue;
                }
                assert_eq!((head.path.as_str(), head.header(TOKEN_HEADER)), ("/command/t", TOKEN));
                connection.body(&head).unwrap();
                match then {
                    Then::Reply(status, json) => drop(connection.reply(status, &prove(TOKEN, json))),
                    Then::Forge => drop(connection.reply(OK, &prove("another", "{\"stdout\":\"\",\"stderr\":\"\",\"code\":0}"))),
                    Then::Leave => {}
                    Then::Keep => kept.push(connection),
                }
            }
        });
        Stand { dir, place, lease }
    }

    impl Stand {
        fn call(&self, words: &[&str]) -> Call {
            let env = Env::from_pairs([(DIR_ENV, self.place.dir())]);
            Call::new(words.iter().map(|word| word.to_string()).collect(), self.dir.path("."), env, self.dir.path("."), 0)
        }

        fn ask(&self) -> Served {
            ask_within("t", &self.call(&["notes"]), SOON)
        }
    }

    #[test]
    fn an_answer_a_hand_over_and_a_refusal_are_told_apart() {
        let answered = stand(Then::Reply(200, "{\"stdout\":\"ü\\n\",\"stderr\":\"e\",\"code\":2}")).ask();
        assert_eq!(answered, Served::Answered(Answer { stdout: "ü\n".into(), stderr: "e".into(), code: 2 }));
        assert_eq!(stand(Then::Reply(200, "{\"handed_over\":true}")).ask(), Served::HandedOver);
        for status in [403, 404, 503] {
            assert_eq!(stand(Then::Reply(status, "{}")).ask(), Served::Not, "{status}: nothing ran");
        }
    }

    #[test]
    fn a_change_that_was_sent_and_not_answered_is_lost_and_never_free_to_run_again() {
        for then in [Then::Leave, Then::Keep, Then::Forge, Then::Reply(200, "{}")] {
            assert!(matches!(stand(then).ask(), Served::Lost(_)));
        }
    }

    #[test]
    fn a_service_of_another_copy_a_dead_one_and_a_switched_off_one_are_not_asked() {
        let stand = stand(Then::Leave);
        let other = Lease { root: "/other/copy".into(), ..stand.lease.clone() };
        stand.place.write(&other, Duration::ZERO).unwrap();
        assert_eq!(stand.ask(), Served::Not);
        let free = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        for gone in [Lease { port: free, ..stand.lease.clone() }, Lease { token: "old".into(), ..stand.lease.clone() }] {
            stand.place.write(&gone, Duration::ZERO).unwrap();
            assert_eq!(stand.ask(), Served::Not);
        }
        stand.place.write(&stand.lease, Duration::ZERO).unwrap();
        assert!(matches!(stand.ask(), Served::Lost(_)), "it is asked again");
        stand.dir.write("service/off", "");
        assert_eq!(stand.ask(), Served::Not);
    }

    #[test]
    fn a_call_arrives_as_it_was_sent() {
        let mut call = Call::new(vec!["note".into(), "a \"b\"\nü".into()], TempDir::new("sent").path("."), Env::from_pairs([("A", "1"), ("B", "")]), "/client".into(), 1);
        call.early = Some(|_| {});
        let there = call_of(&asked(&call), "/service", 9).unwrap();
        assert_eq!((&there.args, &there.cwd, there.kit_root.as_str(), there.now_ms), (&call.args, &call.cwd, "/service", 9));
        assert!(there.early.is_none() && there.env.iter().eq(call.env.iter()));
        for damaged in ["", "{}", "{\"args\":[1],\"cwd\":\"/\",\"env\":{}}", "{\"args\":[],\"cwd\":\"here\",\"env\":{}}"] {
            assert!(call_of(damaged, "/service", 9).is_err(), "{damaged}");
        }
    }

    #[test]
    fn a_line_that_starts_or_awaits_a_program_stays_with_its_caller() {
        let served = |name: &str, line: &str| is_served(name, &line.split(' ').map(str::to_string).collect::<Vec<_>>());
        assert!(served("q", "code --run") && served("t", "notes x") && served("cap", "bug x") && served("builds", "--ended 3") && served("code-graph", "status"));
        assert!(["--run x", "--wait x", "--cancel x", "--worker x", "--run=x"].iter().all(|line| !served("builds", line)));
        assert!(!served("publish", "") && !served("", ""));
        assert!(served(SWEEP, "--check") && served(SWEEP, "--after-build D:/x/target"));
        assert!(["", "--json --check", "--check --json", "--daily-suite", "D:/dev"].iter().all(|line| !served(SWEEP, line)));
    }
}
