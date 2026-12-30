//! The readings of a shell line that a closed name or an address may stand in: as written, as the shell joins it, and with
//! its quotes and escapes taken out whatever they do there. None works out what a pattern may become.

/// The escape signs of bash, PowerShell and cmd.
const ESCAPES: [char; 3] = ['\\', '`', '^'];

pub struct Readings {
    pub texts: Vec<String>,
}

/// Whether a `$'..'` word spells a letter by its number (`$'\x64'`).
fn numbers_a_letter(line: &str) -> bool {
    let spans = line.split("$'").skip(1).map(|rest| rest.split('\'').next().unwrap_or(""));
    spans.flat_map(|span| span.split('\\').skip(1)).any(|escape| escape.starts_with(['x', 'u', 'U']) || escape.starts_with(|c: char| c.is_digit(8)))
}

/// The line without the quotes that the shell takes out; a quote inside other quotes stays. None when they do not close.
fn as_joined(line: &str, shell: &str) -> Option<String> {
    let escape = if shell == "powershell" { '`' } else { '\\' };
    let (mut open, mut is_escaped) = (None, false);
    let mut out = String::with_capacity(line.len());
    for sign in line.chars() {
        let is_quote = matches!(sign, '"' | '\'') && !is_escaped;
        is_escaped = sign == escape && !is_escaped && open != Some('\'');
        match open {
            None if is_quote => open = Some(sign),
            Some(quote) if is_quote && quote == sign => open = None,
            _ => out.push(sign),
        }
    }
    open.is_none().then_some(out)
}

impl Readings {
    /// The error says why the line cannot be read.
    pub fn of(command: &str, shell: &str) -> Result<Readings, &'static str> {
        if numbers_a_letter(command) {
            return Err("spells a letter by its number inside $'..'");
        }
        let one_line = command.replace("\r\n", "\n");
        let one_line = ESCAPES.iter().fold(one_line, |text, escape| text.replace(&format!("{escape}\n"), ""));
        let joined = as_joined(&one_line, shell).ok_or("holds a quote that does not close")?;
        let unquoted = one_line.replace("$'", "").replace("$\"", "").replace(['"', '\'', '`', '^'], "");
        let bare = unquoted.replace('\\', "");
        Ok(Readings { texts: vec![command.to_string(), joined, unquoted, bare] })
    }
}
