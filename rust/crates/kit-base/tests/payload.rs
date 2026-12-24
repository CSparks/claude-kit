mod common;

use kit_base::jstext::to_json;
use kit_base::stdin::{parse_payload, shell_command, PayloadError};
use serde_json::{json, Value};

fn call(command: &str, extra: &str) -> String {
    format!(r#"{{"tool_name":"Bash","tool_input":{{"command":"{command}"}},"other":{extra}}}"#)
}

#[test]
fn a_lone_surrogate_in_the_command_keeps_the_command() {
    let payload = parse_payload(&call(r"rm -rf src \ud800 x", "1")).expect("read");
    assert_eq!(shell_command(&payload), Some("rm -rf src \u{fffd} x"));
    let low = parse_payload(&call(r"a\udfffb", "1")).expect("read");
    assert_eq!(shell_command(&low), Some("a\u{fffd}b"));
    let pair = parse_payload(&call(r"\ud83d\ude00\ud800A", "1")).expect("read");
    assert_eq!(shell_command(&pair), Some("\u{1f600}\u{fffd}A"));
}

#[test]
fn a_lone_surrogate_elsewhere_leaves_the_command_alone() {
    let payload = parse_payload(&call("git push", r#""\ud800""#)).expect("read");
    assert_eq!(shell_command(&payload), Some("git push"));
}

#[test]
fn numbers_beyond_range_and_deep_nesting_are_read() {
    let payload = parse_payload(&call("ls", "[1e999,-1e999,1.0,-0,1e-7]")).expect("read");
    assert_eq!(to_json(&payload["other"]), "[null,null,1,0,1e-7]");
    let deep = format!("{}{}", "[".repeat(600), "]".repeat(600));
    let payload = parse_payload(&call("ls", &deep)).expect("read");
    assert_eq!(shell_command(&payload), Some("ls"));
}

#[test]
fn no_input_and_unreadable_input_are_told_apart() {
    assert_eq!(parse_payload(""), Err(PayloadError::NoInput));
    assert_eq!(parse_payload(" \r\n"), Err(PayloadError::NoInput));
    let endless = "[".repeat(100_000);
    for text in ["{", "{} x", "{'a':1}", "[1,]", "01", "\"a\u{1}\"", "\u{feff}{}", endless.as_str()] {
        assert!(matches!(parse_payload(text), Err(PayloadError::Unparsable(_))), "{text:.20}");
    }
    for text in ["null", "[]", "7", "\"x\""] {
        assert!(matches!(parse_payload(text), Err(PayloadError::Unparsable(_))), "{text}");
    }
}

#[test]
fn the_reading_agrees_with_json_parse() {
    let texts = json!([
        r#"{"b":1,"a":[true,false,null],"b":2}"#,
        r#" { "2" : 1 , "1" : { } , "s" : "\"\\\/\b\f\n\r\t\u0041\u00e9" } "#,
        r#"[0,-0,10,1.5,1e3,1E+2,1.25e-10,123456789012,9007199254740993,1e400]"#,
        r#"[[[]],{},""]"#,
        "{",
        "tru",
        "[1,]",
        "1 2",
        "+1",
        ".5",
        "1.",
    ]);
    let script = "console.log(JSON.stringify(input.map((t) => { try { return JSON.stringify(JSON.parse(t)); } catch { return null; } })));";
    let theirs = common::node(script, &texts);
    let ours: Vec<Value> = texts
        .as_array()
        .expect("list")
        .iter()
        .map(|t| kit_base::jsjson::parse(t.as_str().expect("text")).map(|v| Value::from(to_json(&v))).unwrap_or(Value::Null))
        .collect();
    assert_eq!(theirs, Value::from(ours));
}
