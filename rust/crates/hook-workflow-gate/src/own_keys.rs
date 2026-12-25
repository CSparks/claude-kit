//! `model` and `label` as direct keys of the call's own options object: an object literal given as a later argument, or
//! each of those it chooses between (`a ? {..} : {..}`, `a || {..}`). A key of a nested call, object or template belongs to
//! something else. The JavaScript searches the whole argument text.

use kit_base::jstext;

/// Whether the options hold a `model` key and a tagged `label` key, in every object they may be. `args` is masked code starting at byte `args_start`
/// of `script`.
pub fn own_keys(script: &str, args: &str, args_start: usize) -> (bool, bool) {
    let original = script.as_bytes();
    let (mut model, mut label) = (false, false);
    let mut whole: Option<(bool, bool)> = None;
    let mut depth = 0usize;
    let mut later_argument = false;
    let mut argument_from = 0;
    let mut in_options = false;
    for (at, byte) in args.bytes().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => {
                if depth == 0 && byte == b'{' && later_argument && may_open_options(jstext::trim(&args[argument_from..at])) {
                    in_options = true;
                    (model, label) = (false, false);
                }
                depth += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if in_options && depth == 0 {
                    in_options = false;
                    let (models, labels) = whole.unwrap_or((true, true));
                    whole = Some((models && model, labels && label));
                }
            }
            b',' if depth == 0 => {
                later_argument = true;
                argument_from = at + 1;
            }
            _ => {}
        }
        // A property starts after the object's `{` or a `,` between its properties.
        if in_options && depth == 1 && (byte == b'{' || byte == b',') {
            model |= value_of(&args[at + 1..], "model").is_some();
            if let Some(value) = value_of(&args[at + 1..], "label") {
                let value = args_start + args.len() - value.len();
                label |= matches!(original.get(value), Some(b'"' | b'\'' | b'`')) && original.get(value + 1) == Some(&b'[');
            }
        }
    }
    whole.unwrap_or_default()
}

/// Whether a `{` after `before` is the argument itself or one it chooses.
fn may_open_options(before: &str) -> bool {
    before.is_empty() || ["?", ":", "||", "&&"].iter().any(|chosen| before.ends_with(chosen))
}

/// What follows `key:` when `text` opens with that property.
fn value_of<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let rest = text.trim_start_matches(jstext::is_space).strip_prefix(key)?;
    Some(rest.trim_start_matches(jstext::is_space).strip_prefix(':')?.trim_start_matches(jstext::is_space))
}
