//! Decisions of this project that settle a kit or framework matter and are not yet a kit or framework decision
//! (scripts/decision-promotion.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_store::cache::{decision_texts, Front};
use kit_store::tickets::id_utils::compare_ids;
use kit_store::tickets::js_text::locale_compare;
use regex::Regex;

use crate::decision_facts::decisions;
use crate::Ctx;

const SHOWN: usize = 3;
const TITLE_MAX: usize = 110;
/// Whose decisions a promotion ends up in.
const HOMES: [&str; 2] = ["KIT", "RG"];

static CONCERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i-u:\b(?:broker|nextest|claude-kit|kit-d[0-9]+|hooks?|dispatch(?:-guard)?|orient|patch-worker|sub-?agents?|test tiers?|tiered|build slots?|rapid-game|framework|shared crates?|rg-[a-z]+|cargo profile|target dir)\b)",
    )
    .expect("fixed pattern")
});

/// Every `WORD-D<digits>` of the text that is a whole word.
fn cited(text: &str, into: &mut HashSet<String>) {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = text.as_bytes();
    for (at, _) in text.match_indices("-D") {
        let from = bytes[..at].iter().rposition(|b| !word(*b)).map_or(0, |b| b + 1);
        let to = bytes[at + 1..].iter().position(|b| !word(*b)).map_or(bytes.len(), |b| at + 1 + b);
        into.insert(String::from_utf8_lossy(&bytes[from..to]).into_owned());
    }
}

fn is_own(decision: &Front) -> bool {
    let name = decision.file.rsplit('/').next().unwrap_or("");
    let Some((key, rest)) = name.split_once("-D") else { return false };
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_uppercase()) && !HOMES.contains(&key) && rest.starts_with(|c: char| c.is_ascii_digit())
}

pub fn section(ctx: &mut Ctx) {
    let env = &ctx.call.env;
    let all = decisions(env, &ctx.root);
    let mut flagged: Vec<(&Front, String)> = all
        .iter()
        .flatten()
        .filter(|d| is_own(d) && d.fields.is_some() && d.field("promoted").is_empty())
        .filter_map(|d| {
            let text = format!("{} {}", d.title, d.summary);
            Some((d, CONCERN.find(&text)?.as_str().to_lowercase()))
        })
        .collect();
    if flagged.is_empty() {
        return;
    }
    let mut known = HashSet::new();
    match decision_texts(env, &HOMES) {
        Ok(texts) => texts.iter().for_each(|text| cited(text, &mut known)),
        Err(why) => return ctx.out.push(format!("!! unpromoted kit and framework decisions: {why}")),
    }
    flagged.retain(|(d, _)| !known.contains(&d.id));
    if flagged.is_empty() {
        return;
    }
    flagged.sort_by(|(a, _), (b, _)| locale_compare(b.field("date"), a.field("date")).then_with(|| compare_ids(&b.id, &a.id)));
    ctx.out.push(format!(
        "--- UNPROMOTED KIT/FRAMEWORK DECISIONS (KIT-D111): {} in this store; each is a rule the next project will not see ---",
        flagged.len()
    ));
    ctx.out.extend(flagged.iter().take(SHOWN).map(|(d, why)| {
        let title: Vec<u16> = d.title.encode_utf16().take(TITLE_MAX).collect();
        format!("  {} ({}) {} [{why}]", d.id, d.field("date"), String::from_utf16_lossy(&title))
    }));
    let script = jspath::join(Style::native(), &[&ctx.call.kit_root, "scripts", "decision-promotion.mjs"]);
    ctx.out.push(format!(
        "  promote to a KIT/RG decision that cites the id, or add \"promoted: none (<why>)\"; full list: node {script} --root {}",
        ctx.root
    ));
    ctx.out.push(String::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_counts_only_as_a_whole_word() {
        let mut found = HashSet::new();
        cited("see RDG-D065, aRDG-D066 (GG-D109)#2 RDG-D067x é-D1", &mut found);
        for (id, wanted) in [("RDG-D065", true), ("RDG-D066", false), ("GG-D109", true), ("RDG-D067", false)] {
            assert_eq!(found.contains(id), wanted, "{id}: {found:?}");
        }
    }
}
