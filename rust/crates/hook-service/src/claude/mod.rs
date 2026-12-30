//! One hook event of Claude Code, whose hook line (hooks/hooks.json) starts `kit-hook claude <event> [<part>/<of>]`.
//!
//! A tool call that no check judged is refused, by this program or, when it cannot run at all, by `onFailure` of its line. Any
//! other event goes on and the transcript says so. The program ends with 0: a refusal is in what it prints.

mod parts;
pub(crate) mod reply;

use std::time::{Duration, Instant};

use hook_core::Event;
use kit_base::{stdin, Env};

use crate::client::{ask, own_root, Asked};
use crate::lease::Place;
use crate::said::Said;

pub use parts::Part;
pub use reply::Printed;

/// The `timeout` of every line of hooks.json, in seconds. Claude Code ends the program then.
pub const LINE_TIMEOUT_S: u64 = 600;
/// For the service and the program after it together: an answer is to be there before Claude Code gives up.
const LIMIT: Duration = Duration::from_secs(LINE_TIMEOUT_S - 60);

/// Claude Code cuts a text of a hook at 10,000 characters, so an event with more to say has several lines, a part each.
pub fn parts_of(event: Event) -> usize {
    match event {
        Event::SessionStart => 8,
        Event::SubagentStart | Event::UserPromptSubmit => 2,
        _ => 1,
    }
}

fn judge(event: Event, raw: &str, env: &Env) -> Said {
    let mut said = Said::default();
    let judged = stdin::parse_payload(raw).map_err(|why| why.to_string()).and_then(|payload| {
        let root = own_root().ok_or("the kit folder of the program is gone")?;
        let asked = Asked { place: Place::of_session(env, &root), root: &root, env, until: Instant::now() + LIMIT };
        ask(&asked, event.name(), &payload, payload["cwd"].as_str().unwrap_or("")).map_err(|error| error.to_string())
    });
    match judged {
        Ok(answer) => said.hear(event, &answer),
        Err(why) => said.unanswered(event, &why),
    }
    said
}

/// What the line of `part` prints. The first part has the event judged; the others wait for what it leaves them.
pub fn answer(event: Event, part: Part, raw: &str, env: &Env) -> Printed {
    if part.of == 1 {
        return reply::reply(judge(event, raw, env), event);
    }
    let handed = parts::Handed::of(env, event, raw);
    if !part.is_first() {
        return handed.take(part, Instant::now() + LIMIT).map_or_else(Printed::default, |text| reply::context(event, &text));
    }
    let _here = handed.begin();
    let mut said = judge(event, raw, env);
    let mut texts = parts::numbered(&said.context.join("\n"), part.of).into_iter();
    said.context = texts.next().into_iter().collect();
    handed.leave(texts, part.of);
    reply::reply(said, event)
}
