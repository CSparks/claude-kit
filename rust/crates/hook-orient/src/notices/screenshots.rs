//! Where the maintainer's F12 screenshot feedback lies in a rapid-game project, and the newest notes in it
//! (lib/orient/screenshot-feedback.mjs).

use std::time::UNIX_EPOCH;

use kit_base::jstext;
use serde_json::Value;

use crate::clip;

const INTAKE: &str = "target/shots/specimens";
const SIDECAR: &str = ".png.json";
const NOTED_SHOWN: usize = 5;
const SIDECARS_READ_MAX: usize = 40;
const NOTE_MAX: usize = 110;
const MS_PER_MIN: u128 = 60_000;
const MIN_PER_DAY: u128 = 1_440;

pub fn has_intake(root: &str) -> bool {
    std::path::Path::new(root).join(INTAKE).exists()
}

/// Year, month and day of a day count since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

/// The `YYYYMMDDTHHMMSSZ` stamp of a file name, as "YYYY-MM-DD HH:MMZ".
fn stamped(name: &str) -> Option<String> {
    name.as_bytes().windows(16).find_map(|w| {
        let digits = |r: std::ops::Range<usize>| w[r].iter().all(u8::is_ascii_digit);
        (digits(0..8) && w[8] == b'T' && digits(9..15) && w[15] == b'Z').then(|| {
            let s = |r: std::ops::Range<usize>| String::from_utf8_lossy(&w[r]).into_owned();
            format!("{}-{}-{} {}:{}Z", s(0..4), s(4..6), s(6..8), s(9..11), s(11..13))
        })
    })
}

fn when(name: &str, at_ms: u128) -> String {
    stamped(name).unwrap_or_else(|| {
        let minutes = at_ms / MS_PER_MIN;
        let (year, month, day) = civil((minutes / MIN_PER_DAY) as i64);
        let of_day = minutes % MIN_PER_DAY;
        format!("{year:04}-{month:02}-{day:02} {:02}:{:02}Z", of_day / 60, of_day % 60)
    })
}

/// The note of one sidecar on one line, "" when it has none or cannot be read.
fn note_of(file: &std::path::Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let note = json.get("note").and_then(Value::as_str).unwrap_or("");
    note.split(jstext::is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn lines(root: &str) -> Vec<String> {
    let dir = std::path::Path::new(root).join(INTAKE);
    let mut shots: Vec<(u128, String)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(SIDECAR) {
                return None;
            }
            let at = entry.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
            Some((at, name))
        })
        .collect();
    shots.sort_by(|a, b| b.0.cmp(&a.0));
    let noted: Vec<String> = shots
        .iter()
        .take(SIDECARS_READ_MAX)
        .filter_map(|(at, name)| {
            let note = note_of(&dir.join(name));
            let shot = name.strip_suffix(".json").unwrap_or(name);
            (!note.is_empty()).then(|| format!("  {} {shot} — {}", when(name, *at), clip(&note, NOTE_MAX)))
        })
        .take(NOTED_SHOWN)
        .collect();
    let newest = shots.first().map_or_else(String::new, |(at, name)| format!(", newest {}", when(name, *at)));
    let mut out = vec![
        format!("--- SCREENSHOT FEEDBACK (F12): {} — {} shots{newest} ---", dir.to_string_lossy().replace('\\', "/"), shots.len()),
        "  He says \"screenshot feedback\": read that folder first (each .png has its note in .png.json).".to_string(),
    ];
    if !noted.is_empty() {
        out.push("  Newest noted shots (nothing marks one handled):".to_string());
        out.extend(noted);
    }
    out.push(String::new());
    out
}
