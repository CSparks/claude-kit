//! What the server refuses, and what it serves beside the answers.

mod common;

use common::{Store, PAGE};
use serde_json::json;

const ACK_ALL: &str = "/api/mentions/ack-all";
const JSON: (&str, &str) = ("content-type", "application/json");

#[test]
fn another_name_than_this_servers_is_refused_on_every_route() {
    let store = Store::new("host");
    let served = store.serve();
    let (client, port) = (&served.client, served.client.port);
    for host in ["evil.example".to_string(), format!("evil.example:{port}"), format!("127.0.0.1.evil.example:{port}"), format!("127.0.0.1:{}", port ^ 1), "localhost".into(), String::new()] {
        for path in ["/", "/api/resident", "/health", "/api/me", "/assets/app.js", "/api/questions/stream"] {
            let answer = client.raw("GET", path, &[("host", &host)], "");
            assert_eq!(answer.refused(), (403, "bad_host".into()), "{host} {path}");
            assert!(!answer.text.contains("evil"));
        }
    }
    for host in [format!("127.0.0.1:{port}"), format!("LOCALHOST:{port}")] {
        assert_eq!(client.raw("GET", "/api/resident", &[("host", &host)], "").data()["service"], "claude-kit-web");
    }
}

#[test]
fn only_the_page_writes_and_only_json() {
    let store = Store::new("origin");
    let served = store.serve();
    let (client, host) = (&served.client, served.client.host());
    let write = |headers: &[(&str, &str)], body: &str| client.raw("POST", ACK_ALL, &[&[("host", host.as_str())], headers].concat(), body);
    let (own, other) = (format!("http://{host}"), format!("http://127.0.0.1:{}", client.port ^ 1));
    for foreign in [("origin", "http://evil.example"), ("origin", other.as_str()), ("origin", "null"), ("origin", "http://127.0.0.1:5174"), ("sec-fetch-site", "cross-site"), ("sec-fetch-site", "same-site")] {
        assert_eq!(write(&[JSON, foreign], "{}").refused(), (403, "bad_origin".into()), "{foreign:?}");
    }
    for known in [("origin", own.as_str()), ("origin", "http://localhost:5173"), ("sec-fetch-site", "same-origin"), ("sec-fetch-site", "none")] {
        assert_eq!(write(&[JSON, known], "{}").status, 200, "{known:?}");
    }
    for kind in ["application/x-www-form-urlencoded", "text/plain", "multipart/form-data; boundary=x", "application/jsonp"] {
        assert_eq!(write(&[("content-type", kind)], "a=b").refused(), (415, "json_required".into()), "{kind}");
    }
    assert_eq!(write(&[], "").status, 415);
    assert_eq!(write(&[("content-type", "application/json; charset=utf-8")], "").status, 200);
    for broken in ["{", "3", "\"x\""] {
        assert_eq!(write(&[JSON], broken).refused(), (400, "bad_request".into()), "{broken}");
    }
    assert_eq!(write(&[JSON], &json!({ "agent": "x".repeat(200_000) }).to_string()).status, 413);
}

#[test]
fn a_page_that_is_read_shows_and_a_foreign_request_does_not() {
    let store = Store::new("quiet");
    let served = store.serve();
    let host = served.client.host();
    std::thread::sleep(std::time::Duration::from_millis(60));
    let quiet = served.web.quiet_for();
    served.client.raw("GET", "/api/me", &[("host", &host), ("sec-fetch-site", "cross-site")], "");
    served.client.get("/health");
    assert!(served.web.quiet_for() > quiet);
    served.client.get("/api/me");
    assert!(served.web.quiet_for() < quiet);
}

#[test]
fn the_page_answers_its_own_places_and_nothing_outside_its_folder() {
    let store = Store::new("files");
    let served = store.serve();
    let client = &served.client;
    for place in ["/", "/p/TST/t/TST-T001", "/questions?sel=x", "/..%2fsecret.txt", "/%2e%2e/secret.txt", "/assets/..%5c..%5csecret.txt", "/C:%2fWindows%2fwin.ini", "/assets/index.html:x"] {
        let answer = client.get(place);
        assert_eq!((answer.status, answer.text.as_str()), (200, PAGE), "{place}");
        assert!(answer.head.contains("content-type: text/html; charset=utf-8"));
    }
    let script = client.get("/assets/app.js");
    assert!(script.text == "run()" && script.head.contains("content-type: text/javascript"));
    assert_eq!(client.raw("HEAD", "/assets/app.js", &[("host", &client.host())], "").text, "");
    for none in ["/api/nonexistent", "/api", "/health/x", "/api/questions/seen"] {
        let answer = client.get(none);
        assert_eq!(answer.refused(), (404, "not_found".into()), "{none}");
        assert_eq!(answer.json()["error"]["message"], format!("no route for GET {none}"));
    }
    for broken in ["/p/%E0%A4%A", "/api/projects/%E0%A4%A/tickets"] {
        assert_eq!(client.get(broken).refused(), (400, "bad_request".into()), "{broken}");
    }
    let shared = client.raw("GET", "/health", &[("host", &client.host()), ("origin", "http://localhost:5173")], "");
    assert!(shared.head.contains("access-control-allow-origin: http://localhost:5173"));
    assert!(!client.raw("GET", "/health", &[("host", &client.host()), ("origin", "http://evil.example")], "").head.contains("access-control"));
}
