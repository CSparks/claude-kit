//! The files of the built page. An address that names no file is one of the page's own places, so it gets the page.

use kit_base::jspath::{self, Style};
use kit_base::local_files;

use crate::reply::Reply;

const INDEX: &str = "index.html";

fn kind(name: &str) -> &'static str {
    match name.rsplit_once('.').map_or("", |(_, ending)| ending) {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn is_plain(part: &str) -> bool {
    !matches!(part, "." | "..") && !part.contains(['/', '\\', ':', '\0'])
}

fn read(page: &str, parts: &[&str]) -> Option<Reply> {
    let path = jspath::join(Style::native(), &[&[page], parts].concat());
    let body = local_files::is_file(&path).then(|| local_files::read(&path).ok()).flatten()?;
    Some(Reply { status: 200, kind: kind(parts.last()?), body, headers: vec![("cache-control", "no-cache".into())] })
}

/// The answer to a read that no route takes; none when the page is not built.
pub fn file(page: Option<&str>, parts: &[String]) -> Option<Reply> {
    let (page, parts) = (page?, parts.iter().map(String::as_str).collect::<Vec<_>>());
    let named = || (!parts.is_empty() && parts.iter().all(|part| is_plain(part))).then(|| read(page, &parts)).flatten();
    named().or_else(|| read(page, &[INDEX]))
}
