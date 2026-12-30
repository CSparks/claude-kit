//! Only requests that are plainly the page's own are answered: any page open in a browser on this machine can send some here,
//! and a write changes the maintainer's tickets.

use kit_service_link::http::Head;

use crate::reply::Fault;
use crate::request::is_read;
use crate::PAGE_ORIGINS;

const HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];

/// True for a request the browser marks as caused by a page of another site.
pub fn is_from_other_site(head: &Head) -> bool {
    matches!(head.header("sec-fetch-site").to_lowercase().as_str(), "cross-site" | "same-site")
}

fn is_json(kind: &str) -> bool {
    kind.split(';').next().unwrap_or_default().trim_end().eq_ignore_ascii_case("application/json")
}

/// Refuses a name that is not this server's, as one a foreign page was made to resolve to here, and a write that is not sent
/// by its page as JSON.
pub fn admit(head: &Head, port: u16) -> Result<(), Fault> {
    let host = head.header("host").to_lowercase();
    if !HOSTS.iter().any(|own| host == format!("{own}:{port}")) {
        return Err(Fault::new(403, "bad_host", "this server answers only 127.0.0.1 and localhost"));
    }
    if is_read(&head.method) {
        return Ok(());
    }
    let origin = head.header("origin");
    let is_page = PAGE_ORIGINS.contains(&origin);
    let is_own = origin.is_empty() || HOSTS.iter().any(|own| origin == format!("http://{own}:{port}"));
    if !is_page && (is_from_other_site(head) || !is_own) {
        return Err(Fault::new(403, "bad_origin", "a write must come from this server's own page"));
    }
    if !is_json(head.header("content-type")) {
        return Err(Fault::new(415, "json_required", "a write must be sent as application/json"));
    }
    Ok(())
}
