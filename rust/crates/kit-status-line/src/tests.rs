use std::fs::{self, File};
use std::time::{Duration, SystemTime};

use kit_base::served_mark::{self, HOLDS, WATCH_STAMP};
use serde_json::json;

use super::*;

const NOW_MS: i64 = 1_798_617_600_000;
const NOW_S: i64 = NOW_MS / 1000;

/// A home of Claude of its own.
struct Home {
    env: Env,
    dir: String,
}

impl Home {
    fn new(name: &str) -> Home {
        let dir = join(&[&std::env::temp_dir().to_string_lossy(), &format!("kit-status-line-{name}-{}", std::process::id())]);
        let env = Env::from_pairs([("CLAUDE_HOME", dir.as_str())]);
        fs::create_dir_all(served_mark::dir(&env)).unwrap();
        fs::write(join(&[&served_mark::dir(&env), WATCH_STAMP]), "1").unwrap();
        Home { env, dir }
    }

    fn written(&self, file: &str, ago: Duration) {
        File::create(file).unwrap().set_modified(SystemTime::now() - ago).unwrap();
    }

    fn heard(&self, ago: Duration) {
        self.written(&join(&[&served_mark::dir(&self.env), "s1"]), ago);
    }

    /// The first answer that nothing was heard before was this long ago.
    fn unheard(&self, ago: Duration) {
        self.written(&join(&[&self.dir, "usage-seen", "s1.unheard"]), ago);
    }

    fn line(&self, api_ms: i64) -> String {
        self.draw(json!({ "session_id": "s1", "cwd": "/work/game", "cost": { "total_api_duration_ms": api_ms } }))
    }

    fn draw(&self, input: Value) -> String {
        draw(&input, &self.env, NOW_MS)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const LONG: Duration = Duration::from_secs(60);

#[test]
fn a_new_session_that_the_kit_has_not_heard_from_yet_shows_no_alarm() {
    let home = Home::new("new");
    assert_eq!(home.line(0), "[Claude]", "drawn before the session's start is heard of");
    assert_eq!(home.line(0), "[Claude]", "and while it is idle");
    home.heard(Duration::ZERO);
    assert_eq!(home.line(900), "[Claude]", "nor after its first answer");
}

#[test]
fn a_session_that_had_an_answer_unheard_shows_it_until_it_is_heard() {
    let home = Home::new("off");
    home.line(0);
    assert_eq!(home.line(900), "[Claude]", "the mark may be on its way");
    home.unheard(LONG);
    assert!(home.line(900).starts_with(GATES_OFF));
    assert!(home.line(1800).starts_with(GATES_OFF));
    home.heard(Duration::ZERO);
    assert_eq!(home.line(1800), "[Claude]");
    home.heard(HOLDS + LONG);
    assert_eq!(home.line(1800), "[Claude]", "idle since");
}

#[test]
fn an_old_mark_counts_as_none_only_after_an_answer() {
    let home = Home::new("old");
    home.heard(HOLDS + LONG);
    home.line(500);
    assert_eq!(home.line(500), "[Claude]", "an idle or resumed session");
    home.line(900);
    home.unheard(LONG);
    assert!(home.line(900).starts_with(GATES_OFF));
}

#[test]
fn a_resumed_session_whose_time_moved_before_its_start_is_heard_shows_no_alarm() {
    let home = Home::new("resumed");
    home.line(500);
    assert_eq!(home.line(700), "[Claude]");
    home.heard(Duration::ZERO);
    assert_eq!(home.line(700), "[Claude]");
    assert_eq!(home.line(0), "[Claude]", "or whose time began anew");
}

#[test]
fn no_alarm_where_the_kit_is_switched_off_or_marks_nothing() {
    let home = Home::new("excluded");
    fs::write(join(&[&home.dir, "claude-kit-projects.json"]), json!({ "excluded": ["/work"] }).to_string()).unwrap();
    home.line(1);
    home.line(2);
    home.unheard(LONG);
    assert_eq!(home.line(2), "[Claude]");
    fs::remove_file(join(&[&home.dir, "claude-kit-projects.json"])).unwrap();
    assert!(home.line(2).starts_with(GATES_OFF));
    fs::remove_file(join(&[&served_mark::dir(&home.env), WATCH_STAMP])).unwrap();
    assert_eq!(home.line(2), "[Claude]");
}

#[test]
fn it_shows_the_model_the_context_and_the_usage() {
    let home = Home::new("parts");
    assert_eq!(home.draw(Value::Null), "[Claude]");
    let window = |used: f64| json!({ "used_percentage": used, "resets_at": NOW_S + 60 });
    let input = json!({ "model": { "display_name": "Opus 5.6" }, "context_window": { "used_percentage": 41.5 }, "rate_limits": { "seven_day": window(98.6) } });
    assert_eq!(home.draw(input), "[Opus 5.6] | ctx 42% | 5h – · 7d 99%");
}

#[test]
fn kept_usage_yields_to_a_session_that_had_an_answer_and_to_the_end_of_its_window() {
    let home = Home::new("usage");
    let line = |api_ms: i64, used: i64, ends: i64| {
        let window = json!({ "used_percentage": used, "resets_at": ends });
        home.heard(Duration::ZERO);
        home.draw(json!({ "session_id": "s1", "cost": { "total_api_duration_ms": api_ms }, "rate_limits": { "five_hour": window } }))
    };
    let later = NOW_S + 60;
    assert!(line(1, 50, later).contains("5h 50%"));
    assert!(line(1, 40, later).contains("5h 50%"), "an idle session repeats old numbers");
    assert!(line(2, 10, later).contains("5h 10%"), "usage was reset");
    assert!(line(2, 90, NOW_S - 1).contains("5h 10%"), "its window is over");
    let kept: Value = serde_json::from_str(&fs::read_to_string(join(&[&home.dir, "usage-snapshot.json"])).unwrap()).unwrap();
    assert_eq!(kept, json!({ "updated_at": NOW_S, "five_hour": { "used_percentage": 10, "resets_at": later } }));
}
