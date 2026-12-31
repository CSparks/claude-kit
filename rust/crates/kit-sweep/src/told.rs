//! A receipt in words, by drive and project with sizes and reasons.

use kit_base::iso_time::iso_string;
use kit_broker::builds::receipt::gb;
use serde_json::Value;

use crate::inventory::Reason;

fn size(bytes: &Value) -> String {
    gb(bytes.as_f64().unwrap_or(0.0))
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn count(value: &Value) -> u64 {
    value.as_u64().unwrap_or(0)
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

const TO_THE_MINUTE: usize = "2026-01-31T08:05".len();

/// `2026-01-31 08:05` of a time in ISO form.
pub fn minute(at: &str) -> String {
    at.chars().take(TO_THE_MINUTE).collect::<String>().replace('T', " ")
}

fn used(row: &Value) -> String {
    let days = |key: &str| row[key].as_f64().unwrap_or(0.0).floor();
    match (days("newestDays"), days("oldestDays")) {
        (from, to) if from == to => format!("last used {to}d ago"),
        (from, to) => format!("last used {from}-{to}d ago"),
    }
}

fn kind(row: &Value) -> &str {
    match text(&row["kind"]) {
        "incremental" => "incremental sessions",
        "test" => "test programs",
        "unit" => "compiled units",
        "folder" => "whole idle folder",
        other => other,
    }
}

fn reason(row: &Value) -> &str {
    match text(&row["reason"]) {
        idle if idle == Reason::Idle.text() => "unused past the idle limit",
        stale if stale == Reason::Stale.text() => "compile cache unused for over a day, on a drive that is filling",
        _ => "least recently used, to get the drive back within its limits",
    }
}

fn drive(d: &Value, is_dry: bool) -> Vec<String> {
    let need = d["need"].as_f64().unwrap_or(0.0);
    let state = if need > 0.0 { format!("needs {} GB cleared", gb(need)) } else { "within its limits".to_string() };
    let of = if d["clearable"].is_null() { String::new() } else { format!(" of {} GB clearable", size(&d["clearable"])) };
    let waits = if d["waiting"] == true { "; nothing more could be cleared a moment ago, not tried again yet" } else { "" };
    let mut lines = vec![
        format!("{} {} GB free of {} (floor {}); build output {} GB (cap {}); {state}", text(&d["id"]), size(&d["free"]), size(&d["total"]), size(&d["floor"]), size(&d["output"]), size(&d["cap"])),
        format!("  {} {} GB{of}{waits}", if is_dry { "would clear" } else { "cleared" }, size(&d["cleared"])),
    ];
    if d["cut"] == true {
        lines.push("  stopped at its time limit; the next run carries on from here".to_string());
    }
    if count(&d["unread"]) > 0 {
        let is_short = d["free"].as_f64() < d["floor"].as_f64();
        lines.push(format!("  {} profile folder(s) not read yet{}", d["unread"], if is_short { "" } else { ", so nothing goes for the cap until they are" }));
    }
    if count(&d["stale"]) > 0 {
        lines.push(format!("  {} size(s) as last recorded, the folders were built into since", d["stale"]));
    }
    let mut projects: Vec<(&String, &Value)> = d["projects"].as_object().into_iter().flatten().collect();
    projects.sort_by_key(|(_, bytes)| std::cmp::Reverse(count(bytes)));
    for (project, bytes) in projects {
        lines.push(format!("  {project}: {} GB", size(bytes)));
        for row in rows(&d["rows"]).filter(|row| text(&row["project"]) == project) {
            let act = if is_dry { "would remove" } else { "removed" };
            lines.push(format!("    {act} {} GB, {} {}, {}: {} ({})", size(&row["bytes"]), row["count"], kind(row), used(row), reason(row), text(&row["folder"])));
        }
    }
    lines
}

/// Said by every run that did not look everywhere for build folders.
fn looked(receipt: &Value) -> Option<String> {
    let (walked, looked) = (&receipt["walked"], &receipt["lookedFor"]);
    if *walked == true || looked.is_null() {
        return None;
    }
    let when = looked["oldest"].as_f64().filter(|at| *at > 0.0).map_or_else(|| "no date recorded".to_string(), |at| format!("{} UTC", minute(&iso_string(at as i64))));
    let why = if walked.is_null() { "this run did not look for new build folders (--walk does)" } else { "this run looked for new build folders until its time was up" };
    let never = count(&looked["never"]);
    let unseen = if never > 0 { format!(", {never} project folder(s) not looked in yet") } else { String::new() };
    Some(format!("{why}: any made since the last look may be missing; last look: {when}{unseen}"))
}

pub fn receipt_lines(receipt: &Value) -> Vec<String> {
    if receipt["busy"] == true {
        return vec!["build-sweep: another sweep is running, nothing done".to_string()];
    }
    let is_dry = receipt["dryRun"] == true;
    let more = |key: &str, words: &str| if count(&receipt[key]) > 0 { format!(", {}{words}", receipt[key]) } else { String::new() };
    let mut lines = vec![
        format!("build-sweep {}{}: {} build folder(s), {} profile folder(s)", if is_dry { "(nothing deleted) " } else { "" }, text(&receipt["root"]), receipt["buildDirs"], receipt["profiles"]),
        format!(
            "{} {} item(s), {} GB{}{}",
            if is_dry { "would remove" } else { "removed" },
            receipt["removed"],
            size(&receipt["bytes"]),
            more("wholeDirs", " of them whole idle folders"),
            more("failed", " failed")
        ),
    ];
    lines.extend(looked(receipt));
    lines.extend(rows(&receipt["drives"]).flat_map(|d| drive(d, is_dry)));
    for held in rows(&receipt["held"]) {
        let date = if text(&held["date"]).is_empty() { String::new() } else { format!(", {}", text(&held["date"])) };
        let why = if text(&held["reason"]).is_empty() { String::new() } else { format!(" ({}{date})", text(&held["reason"])) };
        lines.push(format!("on hold, never touched: {} {} GB{why}", text(&held["dir"]), size(&held["bytes"])));
    }
    lines.extend(rows(&receipt["unverifiedDirs"]).map(|dir| format!("unverified, never touched: {} {} GB, no cargo signature", text(&dir["dir"]), size(&dir["bytes"]))));
    lines.extend(rows(&receipt["kept"]).map(|kept| {
        format!("kept: {} GB in {} file(s) of {} that no cargo record claims (programs copied there by hand look the same as cargo's)", size(&kept["bytes"]), kept["count"], text(&kept["dir"]))
    }));
    lines.extend(rows(&receipt["skipped"]).map(|left| format!("skipped {}: {}", text(&left["repo"]), text(&left["reason"]))));
    lines
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_receipt_names_every_drive_project_and_reason() {
        const GIB: u64 = 1 << 30;
        let row = |project: &str, kind: &str, reason: &str, days: (f64, f64)| json!({ "project": project, "folder": format!("D:/{project}/target/debug"), "kind": kind, "reason": reason, "count": 2, "bytes": GIB, "newestDays": days.0, "oldestDays": days.1 });
        let mut receipt = json!({
            "root": "D:/dev", "dryRun": false, "buildDirs": 3, "profiles": 4, "removed": 6, "wholeDirs": 2, "bytes": 3 * GIB, "failed": 1,
            "lookedFor": { "never": 2, "oldest": 1_767_225_900_000u64 },
            "drives": [{
                "id": "D:", "total": 100 * GIB, "free": 50 * GIB, "cap": 20 * GIB, "floor": 10 * GIB, "need": 5 * GIB, "output": 25 * GIB, "clearable": 9 * GIB, "cleared": 3 * GIB,
                "projects": { "small": 5 * GIB, "big": 20 * GIB }, "unread": 1, "stale": 2, "cut": true, "waiting": true,
                "rows": [row("small", "folder", "idle", (15.2, 15.9)), row("big", "incremental", "stale", (1.5, 9.1)), row("big", "test", "limit", (3.0, 3.0))],
            }],
            "held": [{ "dir": "D:/a", "bytes": GIB, "reason": "mine", "date": "2026-01-01" }, { "dir": "D:/b", "bytes": GIB, "reason": "", "date": "" }],
            "unverifiedDirs": [{ "dir": "D:/c", "bytes": GIB }], "kept": [{ "dir": "D:/d", "bytes": GIB, "count": 7 }], "skipped": [{ "repo": "D:/e", "reason": "cargo is compiling in it" }],
        });
        let lines = [
            "build-sweep D:/dev: 3 build folder(s), 4 profile folder(s)",
            "removed 6 item(s), 3.0 GB, 2 of them whole idle folders, 1 failed",
            "this run did not look for new build folders (--walk does): any made since the last look may be missing; last look: 2026-01-01 00:05 UTC, 2 project folder(s) not looked in yet",
            "D: 50.0 GB free of 100.0 (floor 10.0); build output 25.0 GB (cap 20.0); needs 5.0 GB cleared",
            "  cleared 3.0 GB of 9.0 GB clearable; nothing more could be cleared a moment ago, not tried again yet",
            "  stopped at its time limit; the next run carries on from here",
            "  1 profile folder(s) not read yet, so nothing goes for the cap until they are",
            "  2 size(s) as last recorded, the folders were built into since",
            "  big: 20.0 GB",
            "    removed 1.0 GB, 2 incremental sessions, last used 1-9d ago: compile cache unused for over a day, on a drive that is filling (D:/big/target/debug)",
            "    removed 1.0 GB, 2 test programs, last used 3d ago: least recently used, to get the drive back within its limits (D:/big/target/debug)",
            "  small: 5.0 GB",
            "    removed 1.0 GB, 2 whole idle folder, last used 15d ago: unused past the idle limit (D:/small/target/debug)",
            "on hold, never touched: D:/a 1.0 GB (mine, 2026-01-01)",
            "on hold, never touched: D:/b 1.0 GB",
            "unverified, never touched: D:/c 1.0 GB, no cargo signature",
            "kept: 1.0 GB in 7 file(s) of D:/d that no cargo record claims (programs copied there by hand look the same as cargo's)",
            "skipped D:/e: cargo is compiling in it",
        ];
        assert_eq!(receipt_lines(&receipt), lines);
        receipt["dryRun"] = true.into();
        receipt["walked"] = true.into();
        let dry = receipt_lines(&receipt);
        assert!(dry[0].starts_with("build-sweep (nothing deleted) D:/dev") && dry[1].starts_with("would remove 6") && dry[2].starts_with("D: 50.0"), "{dry:?}");
        receipt["busy"] = true.into();
        assert_eq!(receipt_lines(&receipt), ["build-sweep: another sweep is running, nothing done"]);
    }
}
