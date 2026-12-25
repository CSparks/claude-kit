//! The forms a dash word of node, python or perl takes: a switch with no value, one that takes a value, one that brings
//! the program, or one the check does not know. A no-value short flag is known alone and inside a cluster.

/// What one dash word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form<'a> {
    Plain,
    /// Takes a value: its own when `attached`, else the next word.
    Valued { attached: bool },
    /// Brings the program: in its own word, else the next one.
    Code { attached: Option<&'a str> },
    Unknown,
}

impl Form<'_> {
    /// For a word that brings the program, the code it holds itself.
    pub fn into_code(self) -> Option<Option<String>> {
        match self {
            Form::Code { attached } => Some(attached.map(str::to_string)),
            _ => None,
        }
    }
}

struct Flags {
    plain: &'static str,
    valued: &'static str,
    /// The value is optional and only ever attached.
    glued: &'static str,
    code: &'static str,
    long: &'static [&'static str],
    long_valued: &'static [&'static str],
    long_code: &'static [&'static str],
}

const PYTHON: Flags = Flags {
    plain: "bBdEhiIOPqRsStuUvVx?0123456789.",
    valued: "WXQ",
    glued: "",
    code: "cm",
    long: &["version", "help", "help-all", "help-env", "help-xoptions"],
    long_valued: &["check-hash-based-pycs"],
    long_code: &[],
};

// -I, -m and -M also take the next word when nothing is attached.
const PERL: Flags = Flags {
    plain: "acfgnpsStTuUvwWXh",
    valued: "ImM",
    glued: "iFxdDV",
    code: "eE",
    long: &["version", "help"],
    long_valued: &[],
    long_code: &[],
};

// node does not cluster: each short flag is its own word, -pe aside.
const NODE: Flags = Flags {
    plain: "cihv",
    valued: "rC",
    glued: "",
    code: "ep",
    long: &[
        "check", "version", "help", "interactive", "test", "test-only", "watch", "no-warnings", "trace-warnings",
        "trace-uncaught", "trace-deprecation", "no-deprecation", "throw-deprecation", "pending-deprecation",
        "enable-source-maps", "expose-gc", "experimental-vm-modules", "experimental-strip-types",
        "experimental-transform-types", "experimental-test-coverage", "preserve-symlinks", "inspect", "inspect-brk",
        "abort-on-uncaught-exception", "no-addons", "frozen-intrinsics",
    ],
    long_valued: &[
        "require", "import", "loader", "experimental-loader", "conditions", "title", "input-type", "env-file",
        "test-reporter", "test-name-pattern", "test-concurrency",
    ],
    long_code: &["eval", "print"],
};

/// The form of `word`, a word starting with `-` given to the interpreter `name`.
pub fn form_of<'a>(name: &str, word: &'a str) -> Form<'a> {
    let starts = |head: &str| name.get(..head.len()).is_some_and(|h| h.eq_ignore_ascii_case(head));
    let node = starts("node");
    let flags = if node { &NODE } else if starts("py") { &PYTHON } else { &PERL };
    if let Some(long) = word.strip_prefix("--") {
        let (head, value) = long.split_once('=').map_or((long, None), |(n, v)| (n, Some(v)));
        return if long.is_empty() {
            Form::Plain
        } else if flags.long_code.contains(&head) {
            Form::Code { attached: value }
        } else if value.is_some() {
            Form::Plain
        } else if flags.long.contains(&head) {
            Form::Plain
        } else if flags.long_valued.contains(&head) {
            Form::Valued { attached: false }
        } else {
            Form::Unknown
        };
    }
    let cluster = word.strip_prefix('-').unwrap_or("");
    if node {
        let mut chars = cluster.chars();
        return match (cluster, chars.next(), chars.next()) {
            ("pe", ..) => Form::Code { attached: None },
            (_, Some(c), None) if flags.code.contains(c) => Form::Code { attached: None },
            (_, Some(c), None) if flags.valued.contains(c) => Form::Valued { attached: false },
            (_, Some(c), None) if flags.plain.contains(c) => Form::Plain,
            _ => Form::Unknown,
        };
    }
    let perl = !starts("py");
    let mut read = cluster;
    while let Some(flag) = read.chars().next() {
        let rest = &read[flag.len_utf8()..];
        read = rest;
        // These switches of perl take only a number or a list, and the cluster goes on behind it.
        if perl && "l0C".contains(flag) {
            read = behind_value(flag, rest);
            continue;
        }
        if flags.code.contains(flag) {
            return Form::Code { attached: (!rest.is_empty()).then_some(rest) };
        }
        if flags.valued.contains(flag) {
            return Form::Valued { attached: !rest.is_empty() };
        }
        if flags.glued.contains(flag) {
            return Form::Plain;
        }
        if !flags.plain.contains(flag) {
            return Form::Unknown;
        }
    }
    Form::Plain
}

/// What follows the value of perl's `-l` (up to four octal digits), `-0` (octal, or x and hex digits) or `-C`.
fn behind_value(flag: char, rest: &str) -> &str {
    match flag {
        'l' => {
            let digits = rest.bytes().take(4).take_while(|b| (b'0'..=b'7').contains(b)).count();
            &rest[digits..]
        }
        '0' => match rest.strip_prefix('x') {
            Some(hex) => hex.trim_start_matches(|c: char| c.is_ascii_hexdigit()),
            None => rest.trim_start_matches(|c: char| ('0'..='7').contains(&c)),
        },
        // `e` and `E` stay, so that code behind them is still judged.
        _ => rest.trim_start_matches(|c: char| c.is_ascii_digit() || "IOioSALaD".contains(c)),
    }
}

/// True when a dash word the interpreter reads itself, before its script, fits no known form.
pub fn has_unknown_flag<S: AsRef<str>>(name: &str, args: &[S]) -> bool {
    let mut words = args.iter().map(AsRef::as_ref);
    while let Some(word) = words.next() {
        if word == "--" || word.len() < 2 || !word.starts_with('-') {
            return false;
        }
        match form_of(name, word) {
            Form::Unknown => return true,
            Form::Valued { attached: false } => {
                words.next();
            }
            Form::Code { attached } => {
                // What follows python's program is the program's own.
                if name.to_ascii_lowercase().starts_with("py") {
                    return false;
                }
                if attached.is_none() {
                    words.next();
                }
            }
            Form::Plain | Form::Valued { attached: true } => {}
        }
    }
    false
}
