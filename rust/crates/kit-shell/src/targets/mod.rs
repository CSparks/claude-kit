//! What a command names as its target: copies, touches, patches, redirects and git discards.

pub mod blind_printer;
pub mod builds_run_args;
pub mod builds_run_usage;
pub mod code_fed_hits;
pub mod command_word;
pub mod copy_variable;
pub mod file_name_words;
pub mod git_discards;
pub mod git_inner_hits;
pub mod outer_values;
pub mod patch_apply;
pub mod powershell_parameter;
pub mod powershell_runs_code;
pub mod printer_substitutions;
mod quoting;
pub mod redirect_targets;
pub mod shell_copy_target;
pub mod touch_place;
pub mod touch_target;
pub mod variable_leader;
pub mod written_script_hits;

#[cfg(test)]
mod tests;

/// JavaScript's `Number(text)`: blank is zero, anything that is no number literal is NaN.
fn js_number(text: &str) -> f64 {
    let text = kit_base::jstext::trim(text);
    if text.is_empty() {
        return 0.0;
    }
    let radix = match text.get(..2) {
        Some("0x" | "0X") => Some(16),
        Some("0o" | "0O") => Some(8),
        Some("0b" | "0B") => Some(2),
        _ => None,
    };
    if let Some(radix) = radix {
        let digits = &text[2..];
        let value = digits.chars().try_fold(0.0, |v, c| Some(v * f64::from(radix) + f64::from(c.to_digit(radix)?)));
        return value.filter(|_| !digits.is_empty()).unwrap_or(f64::NAN);
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    // Rust also reads `inf` and `nan`, which JavaScript does not.
    if unsigned != "Infinity" && unsigned.chars().any(|c| !(c.is_ascii_digit() || ".eE+-".contains(c))) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

/// A pattern written in this folder; it is fixed, so a failure to compile is a defect of the source.
fn pattern(source: &str) -> regex::Regex {
    regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

fn fancy(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// An alternation of plain words that matches either ASCII case, as JavaScript's `i` flag does without `u`: the
/// Unicode case folding of the regex crates would also take U+212A for `k` and U+017F for `s`.
fn ascii_any_case(alternation: &str) -> String {
    alternation
        .chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase())
            } else {
                c.to_string()
            }
        })
        .collect()
}
