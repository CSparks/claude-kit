use super::*;
use kit_base::jspath::{self, Style};

fn kit_root() -> String {
    jspath::resolve(Style::native(), env!("CARGO_MANIFEST_DIR"), &["..", "..", ".."])
}

#[test]
fn the_message_equals_what_the_frozen_javascript_prints() {
    let file = jspath::join(Style::native(), &[&kit_root(), "hooks", "lib", "rule-block.mjs"]);
    let script = "import { pathToFileURL } from 'node:url'; const m = await import(pathToFileURL(process.argv[1])); \
                  process.stdout.write(JSON.stringify([m.ruleBlockText(), m.RULES_APART_ENV]));";
    let out = std::process::Command::new("node").args(["--input-type=module", "-e", script, &file]).output().expect("node runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let (text, variable): (String, String) = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!((rules_message(&kit_root()).expect("the register"), RULES_APART_ENV), (text, variable.as_str()));
}

#[test]
fn a_missing_register_is_an_error() {
    assert!(rules_message(&jspath::join(Style::native(), &[&kit_root(), "no-such-kit"])).unwrap_err().contains("register.tsv"));
}

#[test]
fn the_apart_switch_is_the_value_one() {
    assert!(!rules_apart(&Env::empty(true)));
    assert!(rules_apart(&Env::from_pairs([(RULES_APART_ENV, "1")])));
    assert!(!rules_apart(&Env::from_pairs([(RULES_APART_ENV, "0")])));
}
