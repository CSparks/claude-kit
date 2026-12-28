//! The cargo command as records and log lines name it, with nothing secret in it. Every place that writes a command takes its
//! text from here.

use std::sync::LazyLock;

use regex::{Captures, Regex};

const MASK: &str = "***";
const COMMAND_CHARS: usize = 300;
/// A name that holds one of these names a secret.
const SECRET_PARTS: [&str; 7] = ["token", "secret", "password", "passwd", "passphrase", "credential", "authoriz"];
/// A word of a name that is one of these does, too.
const SECRET_WORDS: [&str; 3] = ["auth", "pass", "pwd"];

static NAMED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([A-Za-z0-9_.-]+)["'\s]*([=:])"#).expect("fixed pattern"));
static URL_USER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(://)[^\s"'<>]*@"#).expect("fixed pattern"));

pub fn cut(text: &str) -> String {
    text.chars().take(COMMAND_CHARS).collect()
}

/// `text` without the user part of any URL in it.
pub fn without_url_users(text: &str) -> String {
    URL_USER.replace_all(text, |found: &Captures| format!("{}{MASK}@", &found[1])).into_owned()
}

fn names_a_secret(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(['-', '_', '.']);
    SECRET_PARTS.iter().any(|part| name.contains(part)) || words.any(|word| SECRET_WORDS.contains(&word) || word.ends_with("key") || word.ends_with("keys"))
}

/// One argument with all that follows the first secret's name masked. The `::` of a test's path gives no name a value.
fn masked(arg: &str) -> String {
    let gives_value = |found: &Captures| {
        let sign = found.get(2).expect("the pattern has it");
        let is_path = sign.as_str() == ":" && arg[sign.end()..].starts_with(':');
        (!is_path && names_a_secret(&found[1])).then(|| sign.end())
    };
    match NAMED.captures_iter(arg).find_map(|found| gives_value(&found)) {
        Some(end) => without_url_users(&arg[..end]) + MASK,
        None => without_url_users(arg),
    }
}

/// `cargo` with `args`: no program path, no folder and no secret.
pub fn command_text(args: &[String]) -> String {
    let mut text = String::from("cargo");
    let mut is_value = false;
    for arg in args {
        text.push(' ');
        if is_value {
            text.push_str(MASK);
            is_value = false;
        } else {
            text.push_str(&masked(arg));
            is_value = arg.starts_with('-') && !arg.contains(['=', ':']) && names_a_secret(arg);
        }
    }
    cut(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "hunter2";

    fn shown(args: &[&str]) -> String {
        let text = command_text(&args.iter().map(|arg| arg.replace("SECRET", SECRET)).collect::<Vec<_>>());
        assert!(!text.contains(SECRET), "a secret is shown by the call with {} arguments that starts {}", args.len(), args[0]);
        text
    }

    #[test]
    fn every_form_of_a_secret_is_masked() {
        assert_eq!(shown(&["install", "--token", "SECRET", "x"]), "cargo install --token *** x");
        assert_eq!(shown(&["install", "--token=SECRET", "x"]), "cargo install --token=*** x");
        assert_eq!(shown(&["build", "--config", "registries.mine.token = \"SECRET\""]), "cargo build --config registries.mine.token =***");
        assert_eq!(shown(&["build", "--config=registry={index=\"a\", \"token\"=\"SECRET\"}"]), "cargo build --config=registry={index=\"a\", \"token\"=***");
        assert_eq!(shown(&["run", "--", "--api-key", "SECRET", "API_KEY=SECRET", "apiKey:SECRET", "level=3"]), "cargo run -- --api-key *** API_KEY=*** apiKey:*** level=3");
        assert_eq!(shown(&["run", "--", "Authorization: Bearer SECRET"]), "cargo run -- Authorization:***");
        assert_eq!(shown(&["install", "--git", "https://me:SECRET@host/x"]), "cargo install --git https://***@host/x");
        assert_eq!(shown(&["install", "--git=ssh://SECRET@host/x?access_token=SECRET"]), "cargo install --git=ssh://***@host/x?access_token=***");
        // Cut after it is masked, so no half of a secret is left at the end.
        let long = "a".repeat(COMMAND_CHARS - "cargo test  --token hun".len());
        assert!(!shown(&["test", &long, "--token", "SECRET"]).contains("hun"));
    }

    #[test]
    fn a_test_filter_stays_readable_in_the_log() {
        let line = "test -p game --lib token::tests::a_secret_is_kept password_check -- --exact keys::press --test-threads=4 --skip auth";
        assert_eq!(command_text(&line.split(' ').map(str::to_string).collect::<Vec<_>>()), format!("cargo {line}"));
    }
}
