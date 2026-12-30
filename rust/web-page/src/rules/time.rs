//! Times as a person reads them, in the words of the browser's own language.

use js_sys::Date;
use wasm_bindgen::prelude::{wasm_bindgen, JsValue};

const MINUTE_MS: f64 = 60_000.0;
const HOUR_MS: f64 = 60.0 * MINUTE_MS;
const DAY_MS: f64 = 24.0 * HOUR_MS;
const WEEK_MS: f64 = 7.0 * DAY_MS;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(extends = Date)]
    type Spoken;
    #[wasm_bindgen(method, js_name = toLocaleString)]
    fn in_words(this: &Spoken, language: &JsValue, parts: &JsValue) -> String;
    #[wasm_bindgen(method, js_name = toLocaleDateString)]
    fn date_in_words(this: &Spoken, language: &JsValue, parts: &JsValue) -> String;
    #[wasm_bindgen(method, js_name = toLocaleTimeString)]
    fn time_in_words(this: &Spoken, language: &JsValue, parts: &JsValue) -> String;
}

/// Which parts of a time are said, and how.
fn parts(named: &[(&str, &str)]) -> JsValue {
    let parts = js_sys::Object::new();
    for (name, how) in named {
        // Setting a field of a new object cannot fail.
        let _ = js_sys::Reflect::set(&parts, &(*name).into(), &(*how).into());
    }
    parts.into()
}

fn date(stamp: &str) -> Spoken {
    JsValue::from(Date::new(&stamp.into())).into()
}

/// `5m ago`, `3h ago`, `2d ago`, and the date after a week. A stamp that is none comes back as it is.
pub fn ago(stamp: &str) -> String {
    let at = date(stamp);
    let passed = Date::now() - at.get_time();
    if passed.is_nan() {
        stamp.to_string()
    } else if passed < HOUR_MS {
        format!("{}m ago", (passed / MINUTE_MS).max(0.0).floor())
    } else if passed < DAY_MS {
        format!("{}h ago", (passed / HOUR_MS).floor())
    } else if passed < WEEK_MS {
        format!("{}d ago", (passed / DAY_MS).floor())
    } else {
        at.date_in_words(&JsValue::UNDEFINED, &JsValue::UNDEFINED)
    }
}

/// The whole time.
pub fn full(stamp: &str) -> String {
    date(stamp).in_words(&JsValue::UNDEFINED, &JsValue::UNDEFINED)
}

/// Such as `Dec 8, 3:36 PM`.
pub fn short(stamp: &str) -> String {
    date(stamp).in_words(&JsValue::UNDEFINED, &parts(&[("month", "short"), ("day", "numeric"), ("hour", "numeric"), ("minute", "2-digit")]))
}

/// The numbers of `YYYY-MM-DD`, and of `HH:MM` when it follows.
fn numbers(stamp: &str) -> Option<([i32; 3], Option<[i32; 2]>)> {
    let number = |text: &str, from: usize, length: usize| text.get(from..from + length).filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))?.parse::<i32>().ok();
    let is = |text: &str, at: usize, marks: &[u8]| text.as_bytes().get(at).is_some_and(|byte| marks.contains(byte));
    let day = [number(stamp, 0, 4)?, number(stamp, 5, 2)?, number(stamp, 8, 2)?];
    if !is(stamp, 4, b"-") || !is(stamp, 7, b"-") {
        return None;
    }
    let has_time = is(stamp, 10, b" T") && is(stamp, 13, b":");
    let time = number(stamp, 11, 2).zip(number(stamp, 14, 2)).filter(|_| has_time).map(|(hour, minute)| [hour, minute]);
    Some((day, time))
}

/// A stamp of a store, which is in local time: `Today 3:36 PM`, `Yesterday`, `Dec 8, 3:36 PM`, `Dec 8, 2025`.
pub fn friendly(stamp: &str) -> String {
    let Some(([year, month, day], time)) = numbers(stamp.trim()) else { return stamp.to_string() };
    let [hour, minute] = time.unwrap_or_default();
    let midnight = |year: i32, month: i32, day: i32| Date::new_with_year_month_day(year as u32, month, day).get_time();
    let at: Spoken = JsValue::from(Date::new_with_year_month_day_hr_min(year as u32, month - 1, day, hour, minute)).into();
    let now = Date::new_0();
    let days = ((midnight(now.get_full_year() as i32, now.get_month() as i32, now.get_date() as i32) - midnight(year, month - 1, day)) / DAY_MS).round();
    let said = match days {
        0.0 => "Today".to_string(),
        1.0 => "Yesterday".to_string(),
        _ if year == now.get_full_year() as i32 => at.date_in_words(&JsValue::UNDEFINED, &parts(&[("month", "short"), ("day", "numeric")])),
        _ => at.date_in_words(&JsValue::UNDEFINED, &parts(&[("month", "short"), ("day", "numeric"), ("year", "numeric")])),
    };
    let time = time.map(|_| at.time_in_words(&JsValue::UNDEFINED, &parts(&[("hour", "numeric"), ("minute", "2-digit")])));
    let between = if [0.0, 1.0].contains(&days) { " " } else { ", " };
    time.map_or(said.clone(), |time| format!("{said}{between}{time}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamp_is_read_with_and_without_its_time() {
        assert_eq!(numbers("2026-12-08 15:36"), Some(([2026, 12, 8], Some([15, 36]))));
        assert_eq!(numbers("2026-12-08T15:36:10Z"), Some(([2026, 12, 8], Some([15, 36]))));
        assert_eq!(numbers("2026-12-08"), Some(([2026, 12, 8], None)));
        for none in ["", "soon", "2026/12/08", "26-12-08 10:00", "2026-12-é"] {
            assert_eq!(numbers(none), None, "{none}");
        }
    }
}
