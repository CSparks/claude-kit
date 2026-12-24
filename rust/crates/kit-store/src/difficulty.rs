//! The dispatch difficulty rubric and the model ladder it maps to (hooks/lib/difficulty.mjs). A brief carries
//! `[difficulty: <tier>; systems=N root=... proof=... ref=... coupling=... context=...]`; each field scores 0, 1 or 2.

use kit_base::jstext;

use crate::js::{self, pattern, DOT};

pub const TIERS: [&str; 4] = ["automation", "medium", "very-hard", "extreme"];
/// Upper bound of each tier's sum.
const TIER_TOPS: [(&str, f64); 4] = [("automation", 1.0), ("medium", 5.0), ("very-hard", 8.0), ("extreme", 12.0)];

/// The scored fields after `systems`, each with its values by score.
pub const FIELDS: [(&str, [&str; 3]); 5] = [
    ("root", ["known", "area", "unknown"]),
    ("proof", ["numeric", "mixed", "judgement"]),
    ("ref", ["yes", "partial", "no"]),
    ("coupling", ["own", "shared", "global"]),
    ("context", ["s", "m", "l"]),
];
/// `(highest count, score)` per band of the `systems` count.
const SYSTEMS_BANDS: [(f64, u32); 3] = [(1.0, 0), (3.0, 1), (f64::INFINITY, 2)];
const MAX_SCORE: u32 = 2;
const MANY_CONCERNS: usize = 2;

pub const RUBRIC_LINES: [&str; 9] = [
    "Difficulty rubric (KIT-T1414): score each field 0, 1 or 2 and add them up.",
    "  systems=N        crates or systems touched: 1 = 0, 2-3 = 1, 4 or more or cross-repo = 2",
    "  root=known|area|unknown          cause known and named = 0, to find in a known area = 1, unknown or global = 2",
    "  proof=numeric|mixed|judgement    a number or a test proves it = 0, mixed = 1, judgement only (visual, design) = 2",
    "  ref=yes|partial|no               a reference or spec exists = 0, partial = 1, none (novel) = 2",
    "  coupling=own|shared|global       own files only = 0, files shared with live writers = 1, global or cross-session = 2",
    "  context=s|m|l                    under 50k tokens = 0, 50k-200k = 1, over 200k = 2",
    "Sum 0-1 automation (haiku, non-judgement work only), 2-5 medium (sonnet), 6-8 very-hard (opus), 9-12 extreme (fable) (KIT-D169).",
    "Split first: systems scoring 2 together with context=l, or a brief with two or more independent concerns, is one dispatch per concern.",
];
pub const EXAMPLE_TAG: &str = "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]";

pub fn family_of_tier(tier: &str) -> &'static str {
    match tier {
        "automation" => "haiku",
        "medium" => "sonnet",
        "very-hard" => "opus",
        "extreme" => "fable",
        _ => "",
    }
}

/// Each family's default effort, used when the job row names another family.
pub fn default_effort(family: &str) -> &'static str {
    match family {
        "haiku" => "low",
        "sonnet" | "fable" => "high",
        "opus" => "medium",
        _ => "",
    }
}

fn band_labels<T: Copy>(bands: &[(f64, T)], low: f64) -> Vec<(String, T)> {
    let text = jstext::number_text;
    bands
        .iter()
        .enumerate()
        .map(|(i, &(top, x))| {
            let from = if i > 0 { bands[i - 1].0 + 1.0 } else { low };
            let label = if top.is_infinite() {
                format!("{}+", text(from))
            } else if from == top {
                text(from)
            } else {
                format!("{}-{}", text(from), text(top))
            };
            (label, x)
        })
        .collect()
}

fn tier_ranges() -> Vec<(String, &'static str)> {
    band_labels(&TIER_TOPS.map(|(tier, top)| (top, tier)), 0.0)
}

/// Each tier word with the sums that give it.
pub fn tier_bands() -> String {
    tier_ranges().iter().map(|(range, tier)| format!("{tier} {range}")).collect::<Vec<_>>().join(" | ")
}

pub fn accepted_value_lines() -> Vec<String> {
    let scored = |pairs: Vec<(String, u32)>| pairs.iter().map(|(v, s)| format!("{v} ({s})")).collect::<Vec<_>>().join(" | ");
    let mut lines = vec![
        format!("Accepted tier names (exact; no other word is accepted): {}", TIERS.join(" | ")),
        "Accepted field values, each with its score:".to_string(),
        format!("  systems=<count>  {}", scored(band_labels(&SYSTEMS_BANDS, 1.0))),
    ];
    lines.extend(FIELDS.iter().map(|(name, values)| {
        format!("  {name}={}", scored(values.iter().zip(0..).map(|(v, s)| (v.to_string(), s)).collect()))
    }));
    let sums: Vec<String> = tier_ranges().iter().map(|(range, tier)| format!("{range} {tier} ({})", family_of_tier(tier))).collect();
    lines.push(format!("Sum to tier (the tag's tier must be the one its sum gives): {}", sums.join(", ")));
    lines
}

pub fn tier_of_sum(sum: u32) -> &'static str {
    TIER_TOPS.iter().find(|(_, top)| f64::from(sum) <= *top).unwrap_or(&TIER_TOPS[TIER_TOPS.len() - 1]).0
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Difficulty {
    pub tier: String,
    /// `(name, value)` as given, the last of a repeated name winning.
    pub fields: Vec<(String, String)>,
    pub scores: Vec<(&'static str, u32)>,
    pub sum: u32,
    pub implied_tier: &'static str,
    pub family: &'static str,
    /// Why the tag does not hold together.
    pub problems: Vec<String>,
}

impl Difficulty {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub fn score(&self, name: &str) -> Option<u32> {
        self.scores.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
    }
}

/// None when the text carries no tag.
pub fn parse_difficulty(text: &str) -> Option<Difficulty> {
    let tag = pattern!(r"(?i)\[difficulty:\s*([^\]]*)\]").captures(text)?;
    let mut parts = tag[1].split(';');
    let tier = jstext::trim(parts.next().unwrap_or("")).to_lowercase();
    let mut out = Difficulty { tier, ..Difficulty::default() };
    for found in pattern!(r"(?i)([a-z]+)\s*=\s*([\w-]+)").captures_iter(parts.next().unwrap_or("")) {
        let (name, value) = (found[1].to_lowercase(), found[2].to_lowercase());
        match out.fields.iter_mut().find(|(n, _)| *n == name) {
            Some(field) => field.1 = value,
            None => out.fields.push((name, value)),
        }
    }
    let known = TIERS.contains(&out.tier.as_str());
    if !known {
        let shown = if out.tier.is_empty() { "(none)" } else { &out.tier };
        out.problems.push(format!("tier \"{shown}\" is not one of {}", TIERS.join(", ")));
    }
    match out.field("systems").map(str::to_string) {
        None => out.problems.push("systems= is missing".into()),
        Some(value) => {
            let n = js::number(&value);
            if n.fract() != 0.0 || !n.is_finite() || n < 1.0 {
                out.problems.push(format!("systems={value} is not a count of 1 or more"));
            } else if let Some(&(_, score)) = SYSTEMS_BANDS.iter().find(|(top, _)| n <= *top) {
                out.scores.push(("systems", score));
            }
        }
    }
    for (name, values) in FIELDS {
        let Some(value) = out.field(name).map(str::to_string) else {
            out.problems.push(format!("{name}= is missing"));
            continue;
        };
        match values.iter().zip(0..).find(|(v, _)| **v == value) {
            Some((_, score)) => out.scores.push((name, score)),
            None => out.problems.push(format!("{name}={value} is not one of {}", values.join("|"))),
        }
    }
    out.sum = out.scores.iter().map(|(_, s)| s).sum();
    let complete = out.scores.len() == FIELDS.len() + 1;
    if complete {
        out.implied_tier = tier_of_sum(out.sum);
        if known && out.implied_tier != out.tier {
            out.problems.push(format!("the scores sum to {}, which is {}, not {}", out.sum, out.implied_tier, out.tier));
        }
    }
    out.family = family_of_tier(out.implied_tier);
    Some(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Assessment {
    /// The paste-ready tag; empty while a field is missing or off its values.
    pub tag: String,
    pub tier: &'static str,
    pub sum: u32,
    pub family: &'static str,
    pub problems: Vec<String>,
}

/// The tag for six field values, its tier derived from their sum.
pub fn assess_fields(fields: &[(&str, &str)]) -> Assessment {
    let names = || std::iter::once("systems").chain(FIELDS.iter().map(|(name, _)| *name));
    let given: Vec<String> = names()
        .filter_map(|name| {
            let value = fields.iter().rev().find(|(n, _)| *n == name).map(|(_, v)| jstext::trim(v))?;
            (!value.is_empty()).then(|| format!("{name}={value}"))
        })
        .collect();
    let Some(probe) = parse_difficulty(&format!("[difficulty: {}; {}]", TIERS[0], given.join(" "))) else {
        return Assessment::default();
    };
    let problems: Vec<String> = probe.problems.iter().filter(|p| !p.starts_with("the scores sum")).cloned().collect();
    if !problems.is_empty() {
        return Assessment { sum: probe.sum, problems, ..Assessment::default() };
    }
    let values: Vec<String> = names().map(|name| format!("{name}={}", probe.field(name).unwrap_or(""))).collect();
    Assessment {
        tag: format!("[difficulty: {}; {}]", probe.implied_tier, values.join(" ")),
        tier: probe.implied_tier,
        sum: probe.sum,
        family: probe.family,
        problems,
    }
}

/// The family a well-formed tag implies, else empty.
pub fn assessed_family(text: &str) -> &'static str {
    parse_difficulty(text).filter(|a| a.problems.is_empty()).map_or("", |a| a.family)
}

/// Why the brief must be split into one dispatch per concern, else empty.
pub fn split_reason(assessment: Option<&Difficulty>, prompt: &str) -> String {
    let Some(assessment) = assessment else {
        return String::new();
    };
    if assessment.score("systems") == Some(MAX_SCORE) && assessment.score("context") == Some(MAX_SCORE) {
        return "it touches four or more systems with an over-200k context".into();
    }
    let listed = pattern!(r"(?im)^\s*(?:concerns?|parts?)\s*:").find(prompt);
    let Some(listed) = listed else {
        return String::new();
    };
    let item = pattern!(&format!(r"^\s*(?:[-*]|\d+[.)])\s+\S{DOT}*"));
    let count = prompt[listed.start()..].split('\n').skip(1).filter(|l| item.is_match(l)).count();
    if count >= MANY_CONCERNS {
        format!("it lists {count} independent concerns")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_scored_and_checked() {
        let good = parse_difficulty(EXAMPLE_TAG).unwrap();
        assert_eq!((good.sum, good.family, good.problems.len()), (3, "sonnet", 0));
        assert_eq!(assessed_family(EXAMPLE_TAG), "sonnet");
        let bad = parse_difficulty("[difficulty: extreme; systems=0 root=x]").unwrap();
        assert_eq!(bad.problems[0], "systems=0 is not a count of 1 or more");
        assert_eq!(bad.problems.len(), 6);
        assert_eq!(parse_difficulty("no tag"), None);
        let built = assess_fields(&[("systems", "4"), ("root", "unknown"), ("proof", "judgement"), ("ref", "no"), ("coupling", "global"), ("context", "l")]);
        assert_eq!((built.tier, built.sum), ("extreme", 12));
        assert_eq!(split_reason(parse_difficulty(&built.tag).as_ref(), ""), "it touches four or more systems with an over-200k context");
        assert_eq!(split_reason(Some(&good), "Concerns:\n- a\n2) b"), "it lists 2 independent concerns");
    }
}
