//! Which git subcommand a command line runs, read past git's global options.

const VALUE_OPTIONS: [&str; 8] =
    ["-C", "-c", "--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitOption {
    pub flag: String,
    /// Empty for a flag without one.
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitCommand {
    /// The lower-case subcommand; empty when the line ends inside the global options.
    pub sub: String,
    /// The tokens after the subcommand.
    pub args: Vec<String>,
    /// The value of `-C`, quotes stripped; empty when absent.
    pub dir: String,
    /// The `-c key=value` settings in first-seen order, keys lower-case.
    pub config: Vec<(String, String)>,
    /// Every global option given, in order.
    pub options: Vec<GitOption>,
}

fn unquote(text: &str) -> &str {
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

/// `words` are the tokens after the `git` word, quotes already respected by the caller's tokenizer.
pub fn git_command<S: AsRef<str>>(words: &[S]) -> GitCommand {
    let mut out = GitCommand::default();
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_ref();
        if !word.starts_with('-') {
            // `ch\eckout` and `che"ck"out` read as the shell reads them; other text is left as written.
            let plain = word.replace(['"', '\'', '\\', '`'], "");
            let named = !plain.is_empty() && plain.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            out.sub = if named { plain.to_lowercase() } else { unquote(word).to_lowercase() };
            out.args = words[i + 1..].iter().map(|w| w.as_ref().to_string()).collect();
            return out;
        }
        let split = if word.starts_with("--") { word.split_once('=') } else { None };
        let (flag, inline) = split.map_or((word, None), |(flag, value)| (flag, Some(value)));
        let separate = inline.is_none() && VALUE_OPTIONS.contains(&flag);
        let value = match inline {
            Some(value) => unquote(value),
            None if separate => words.get(i + 1).map_or("", |w| unquote(w.as_ref())),
            None => "",
        };
        out.options.push(GitOption { flag: flag.to_string(), value: value.to_string() });
        if flag == "-C" {
            out.dir = value.to_string();
        }
        if flag == "-c" {
            let (key, rest) = value.split_once('=').unwrap_or((value, ""));
            let key = key.to_lowercase();
            match out.config.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 = rest.to_string(),
                None => out.config.push((key, rest.to_string())),
            }
        }
        i += if separate { 2 } else { 1 };
    }
    out
}
