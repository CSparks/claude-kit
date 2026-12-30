//! Colours that follow from a name: the same one each time, on every machine.

const TYPE_HUES: [u32; 7] = [190, 170, 215, 245, 275, 305, 335];

fn folded(text: &str, below: u32) -> u32 {
    text.encode_utf16().fold(0, |sum, unit| (sum * 31 + u32::from(unit)) % below)
}

/// The colour of a project.
pub fn project_color(key: &str) -> String {
    format!("hsl({} 62% 52%)", folded(key, 360))
}

/// The hue of a kind of ticket, from the cool end of the wheel.
pub fn type_hue(kind: &str) -> u32 {
    TYPE_HUES[folded(kind, 9973) as usize % TYPE_HUES.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_keeps_its_colour() {
        assert_eq!((project_color("A").as_str(), project_color("AB").as_str()), ("hsl(65 62% 52%)", "hsl(281 62% 52%)"));
        assert_ne!(type_hue("bug"), type_hue("feature"));
    }
}
