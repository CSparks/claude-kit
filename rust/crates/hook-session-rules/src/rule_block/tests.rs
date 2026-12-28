use super::*;

fn kit_root() -> String {
    jspath::resolve(Style::native(), env!("CARGO_MANIFEST_DIR"), &["..", "..", ".."])
}

fn source(list: &str) -> String {
    format!("export const RULE_BLOCK_TITLE = 'T';\n\nexport const RULES = [{list}];\n{BUILDS}")
}

const BUILDS: &str = "export const BUILD_RULES_TITLE = 'B';\nexport const BUILD_RULES = ['one build'];\n";

#[test]
fn the_lines_equal_what_the_javascript_exports() {
    let file = jspath::join(Style::native(), &[&kit_root(), "hooks", "lib", "rule-block.mjs"]);
    let script = "import { pathToFileURL } from 'node:url'; const m = await import(pathToFileURL(process.argv[1])); \
                  process.stdout.write(JSON.stringify([m.ruleBlockLines(), m.ruleBlockText(), m.RULES_APART_FLAG, m.RULES_APART_ENV]));";
    let out = std::process::Command::new("node").args(["--input-type=module", "-e", script, &file]).output().expect("node runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let (lines, text, flag, variable): (Vec<String>, String, String, String) = serde_json::from_slice(&out.stdout).expect("json");
    let block = read_rule_block(&kit_root()).expect("the block parses");
    assert_eq!(block.lines(), lines);
    assert_eq!(block.text(), text);
    assert_eq!((RULES_APART_FLAG, RULES_APART_ENV), (flag.as_str(), variable.as_str()));
}

#[test]
fn literals_comments_and_escapes_are_read() {
    let block = parse_rule_block(&source("\n  // one\n  'a \\'b\\' `c`', /* two */ \"d\\u0041\\ud83d\\ude00\",\n  `e`,\n")).expect("parses");
    assert_eq!(block.standing.rules, ["a 'b' `c`", "dA\u{1F600}", "e"]);
    assert_eq!(block.text(), "T\n- a 'b' `c`\n- dA\u{1F600}\n- e\nB\n- one build");
}

#[test]
fn an_unknown_shape_is_an_error_never_a_shorter_list() {
    for list in ["", "'a' + 'b'", "'a', ...MORE", "'a', NAME", "`a ${x}`", "'a\\x41'", "'a", "'a' 'b'", "'a',,'b'"] {
        assert!(parse_rule_block(&source(list)).is_err(), "{list}");
    }
    assert!(parse_rule_block(&format!("export const RULES = ['a'];\n{BUILDS}")).is_err(), "no title");
    assert!(parse_rule_block(&source("'a'").replace(BUILDS, "")).is_err(), "no build rules");
    assert!(parse_rule_block(&source("'a'").replace("'one build'", "")).is_err(), "empty build rules");
    assert!(parse_rule_block(&format!("{}export const RULES = ['b'];", source("'a'"))).is_err(), "twice");
    assert!(parse_rule_block(&source("'a'").replace("];", "].filter(Boolean);")).is_err(), "a call on the list");
}

#[test]
fn a_missing_file_is_an_error() {
    assert!(read_rule_block(&jspath::join(Style::native(), &[&kit_root(), "no-such-kit"])).is_err());
}

#[test]
fn the_apart_switch_is_the_value_one() {
    assert!(!rules_apart(&Env::empty(true)));
    assert!(rules_apart(&Env::from_pairs([(RULES_APART_ENV, "1")])));
    assert!(!rules_apart(&Env::from_pairs([(RULES_APART_ENV, "0")])));
}
