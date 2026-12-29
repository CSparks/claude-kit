//! A text longer than one hook line may give, handed out over the lines of its event. The lines start together: the first one
//! has the event judged and leaves the parts of the others in the service's folder, and each takes its own away.

use std::fs::{self, File};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use hook_core::Event;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use sha2::{Digest, Sha256};

use crate::lease::Place;

/// Claude Code's limit is 10,000 UTF-16 units; the heading of a part has room beside it.
const MOST_UNITS: usize = 9_800;
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// The first line may start this much after another one, or have ended this much before it.
const APART: Duration = Duration::from_secs(10);
const FOLDER: &str = "parts";

/// The `number`th line of `of`, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    number: usize,
    pub of: usize,
}

impl Part {
    pub const WHOLE: Part = Part { number: 1, of: 1 };

    /// As the hook line writes it: `2/8`.
    pub fn parse(text: &str) -> Option<Part> {
        let (number, of) = text.split_once('/')?;
        let part = Part { number: number.parse().ok()?, of: of.parse().ok()? };
        (1..=part.of).contains(&part.number).then_some(part)
    }

    pub fn is_first(self) -> bool {
        self.number == 1
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The length in bytes of the longest beginning of `text` that fits: to the end of a line where there is one.
fn fitting(text: &str) -> usize {
    let mut taken = 0;
    let end = text.char_indices().find(|(_, c)| {
        taken += c.len_utf16();
        taken > MOST_UNITS
    });
    let Some((end, _)) = end else { return text.len() };
    text[..end].rfind('\n').map_or(end, |line| line + 1)
}

/// `text` in at most `most` parts, numbered when there are several: the agent gets them in the order their lines end.
pub fn numbered(text: &str, most: usize) -> Vec<String> {
    let pieces = split(text, most);
    let of = pieces.len();
    if of < 2 {
        return pieces;
    }
    pieces.iter().enumerate().map(|(at, piece)| format!("[The kit's text, part {} of {of}]\n{piece}", at + 1)).collect()
}

/// `text` in at most `most` pieces that each fit one line. What has no room is counted at the end of the last one.
fn split(text: &str, most: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while !rest.is_empty() && pieces.len() < most {
        let (piece, more) = rest.split_at(fitting(rest));
        pieces.push(piece.to_string());
        rest = more;
    }
    if let Some(last) = pieces.last_mut().filter(|_| !rest.is_empty()) {
        last.push_str(&format!("\n[{} more characters of the kit's text had no room]", units(rest)));
    }
    pieces
}

/// The files by which the lines of one event find each other.
pub struct Handed {
    dir: String,
    /// The same for every line of an event, as each reads the same payload.
    key: String,
    since: SystemTime,
}

/// The first line is at work as long as this lives, however it ends.
pub struct Here(#[allow(dead_code)] Option<File>);

impl Handed {
    pub fn of(env: &Env, event: Event, raw: &str) -> Handed {
        let digest = Sha256::digest(format!("{event}\n{raw}").as_bytes());
        let key = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
        Handed { dir: jspath::join(Style::native(), &[Place::of(env).dir(), FOLDER]), key, since: SystemTime::now() }
    }

    fn file(&self, name: &str) -> String {
        jspath::join(Style::native(), &[&self.dir, &format!("{}.{name}", self.key)])
    }

    pub fn begin(&self) -> Here {
        let _ = fs::create_dir_all(&self.dir);
        self.sweep();
        let file = File::create(self.file("lock")).ok().filter(|file| file.try_lock().is_ok());
        Here(file)
    }

    /// Takes away what no line came for.
    fn sweep(&self) {
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let age = entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|made| self.since.duration_since(made).ok());
            if age.is_some_and(|age| age > Duration::from_secs(super::LINE_TIMEOUT_S)) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Leaves each of the lines after the first its text, an empty one when there is none for it.
    pub fn leave(&self, mut texts: impl Iterator<Item = String>, of: usize) {
        for number in 2..=of {
            let (made, file) = (self.file(&format!("{number}.new")), self.file(&number.to_string()));
            // In one step: a line that looks for it never finds half of it.
            let _ = fs::write(&made, texts.next().unwrap_or_default()).and_then(|()| fs::rename(&made, &file));
        }
    }

    /// True when the text at `file` is of this start and not one of an earlier start that nobody took.
    fn is_fresh(&self, file: &str) -> bool {
        let made = fs::metadata(file).and_then(|meta| meta.modified());
        made.is_ok_and(|made| made + APART >= self.since)
    }

    fn first_is_at_work(&self) -> bool {
        File::open(self.file("lock")).is_ok_and(|file| file.try_lock_shared().is_err())
    }

    /// The text of `part`, once it is there; `None` when it has none or the first line ended without one.
    pub fn take(&self, part: Part, until: Instant) -> Option<String> {
        let file = self.file(&part.number.to_string());
        let begun = Instant::now();
        loop {
            if self.is_fresh(&file) {
                let text = fs::read_to_string(&file).ok()?;
                let _ = fs::remove_file(&file);
                return (!text.is_empty()).then_some(text);
            }
            if Instant::now() >= until || (begun.elapsed() >= APART && !self.first_is_at_work()) {
                return None;
            }
            thread::sleep(LOOK_EVERY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    fn handed(dir: &TempDir, raw: &str) -> Handed {
        let env = Env::from_pairs([("CLAUDE_KIT_HOOK_SERVICE_DIR", dir.path("service").as_str())]);
        Handed::of(&env, Event::SessionStart, raw)
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    #[test]
    fn a_long_text_is_cut_at_line_ends_into_parts_that_fit_and_lose_nothing() {
        let text: String = (0..900).map(|n| format!("line {n} of the \u{1f980} rules, which is as long as a rule is\n")).collect();
        let pieces = split(&text, 8);
        assert!(pieces.len() > 1 && pieces.iter().all(|piece| units(piece) <= MOST_UNITS && piece.ends_with('\n')));
        assert_eq!(pieces.concat(), text);
        let line = "\u{1f980}".repeat(MOST_UNITS);
        assert_eq!(split(&line, 8).concat(), line, "one line longer than a part");
        assert!(split("", 8).is_empty());
    }

    #[test]
    fn several_parts_say_which_they_are_and_one_says_nothing() {
        assert_eq!(numbered("rules", 8), ["rules"]);
        let two = numbered(&"x".repeat(MOST_UNITS + 1), 8);
        assert!(two[0].starts_with("[The kit's text, part 1 of 2]\nx") && two[1] == "[The kit's text, part 2 of 2]\nx");
    }

    #[test]
    fn what_has_no_room_is_counted() {
        let pieces = split(&"x".repeat(MOST_UNITS * 2 + 5), 2);
        assert!(pieces.len() == 2 && pieces[1].ends_with("[5 more characters of the kit's text had no room]"));
    }

    #[test]
    fn each_line_takes_its_part_once_and_no_other_event_does() {
        let dir = TempDir::new("parts");
        let first = handed(&dir, "one");
        let _here = first.begin();
        first.leave(["b".to_string()].into_iter(), 3);
        let part = |text| Part::parse(text).unwrap();
        assert_eq!(handed(&dir, "one").take(part("2/3"), soon()).as_deref(), Some("b"));
        assert_eq!(handed(&dir, "one").take(part("3/3"), soon()), None, "it is left an empty one");
        let nothing = Instant::now();
        assert_eq!(handed(&dir, "two").take(part("2/3"), nothing), None);
        assert_eq!(handed(&dir, "one").take(part("2/3"), nothing), None);
    }

    #[test]
    fn a_line_waits_as_long_as_the_first_one_works() {
        let dir = TempDir::new("parts");
        let first = handed(&dir, "one");
        let here = first.begin();
        assert!(handed(&dir, "one").first_is_at_work());
        drop(here);
        assert!(!handed(&dir, "one").first_is_at_work());
    }

    #[test]
    fn a_part_of_a_line_is_written_as_a_fraction() {
        assert_eq!(Part::parse("1/1"), Some(Part::WHOLE));
        for text in ["0/2", "3/2", "2", "", "a/b"] {
            assert_eq!(Part::parse(text), None, "{text}");
        }
    }
}
