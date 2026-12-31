//! The machines part of the `framework-checked` check: a plan or build brief that adds steps to world generation names
//! the `rg-machines` machines it adds and what each reads through its input jacks, or why the work is no machine. A crate
//! name alone does not say so.

use kit_base::jstext;
use kit_store::frameworks::framework_first::crate_names;
use kit_store::tickets::gate_tokens::FRAMEWORK_CHECKED;

use crate::dispatch_framework::crate_indexed_frameworks;
use crate::js::re;

/// The framework's modular node system. An index without it asks nothing.
const MACHINES_CRATE: &str = "rg-machines";
/// The crate a brief of world generation cites.
const GENERATION_CRATE: &str = "rg-worldgen";

/// What the printed gates say of it.
pub const MACHINES_WANT: &str = "a plan or a build, greenfield or targeted-change brief that adds steps to world generation also names, in the same tag, the rg-machines machines it adds and what each reads through its jacks (`[framework-checked: rg-machines, rg-worldgen; machines: terraces reads heights, roads; woods reads terraces]`), or `machines: none: <why>`; one that only fixes, tests or draws existing generation passes unasked (KIT-T2686)";
/// The forms, for a brief that already carries the crate names.
pub const MACHINES_FORM: &str = "`; machines: <machine> reads <what>; <machine> reads <what>` inside it, or `; machines: none: <why>`, when the work adds world generation steps";

/// The task itself, as its headline puts it.
pub struct Work<'a> {
    pub subject: &'a str,
    /// The description of a dispatch or the first line of a plan.
    pub headline: &'a str,
    pub text: &'a str,
}

/// The first line of a plan with words, without its heading marks.
pub fn plan_headline(plan: &str) -> &str {
    let first = plan.lines().map(jstext::trim).find(|line| !line.is_empty()).unwrap_or("");
    let bare = first.trim_start_matches(['#', ' ']);
    re!(r"(?i)^(?:implementation )?plan\s*(?::|for|to)\s*").find(bare).map_or(bare, |label| &bare[label.end()..])
}

/// Work on what is there already: its headline opens with it and names no addition.
fn keeps_what_is_there(headline: &str) -> bool {
    let task = re!(r"^\s*(?:\[[^\]]*\]\s*)*").replace(headline, "");
    let keeping = re!(r"(?i)^(?:(?:re-?)?(?:fix|test|check|count|measur|prov|draw|render|colou?r|debug|diagnos|repair|profil|audit|review|study|research|record|mov|port|renam|split|trim|document|pictur)(?:e?s|e?d|e|ing)?|verif(?:y|ies|ying)|speed(?:s|ing)? up|builder check)\b");
    keeping.is_match(&task) && !re!(r"(?i)\b(?:add|creat|generat|introduc|implement)(?:e|es|s|ing)?\b").is_match(&task)
}

/// What says that the work adds to world generation, "" when nothing does.
fn adds_generation(work: &Work) -> String {
    if keeps_what_is_there(work.headline) {
        return String::new();
    }
    let tags = re!(r"(?i)\[(?:framework-checked|paths):[^\]]*\]");
    if tags.find_iter(work.text).any(|tag| re!(r"(?i)\brg-worldgen\b").is_match(tag.as_str())) {
        return format!("{GENERATION_CRATE} in a tag of the brief");
    }
    let prose = re!(r"\[[0-9A-Za-z_-]+:[^\]]*\]").replace_all(work.text, " ");
    let prose = re!(r"\S*[/\\]\S*").replace_all(&prose, " ");
    let all = format!("{}.\n{prose}", work.headline);
    let land = re!(r"(?i)\b(?:world[- ]?gen(?:eration|erator)?|overworld|open world|mainland|terraced land)\b(\s+(?:mini)?maps?\b|\s+(?:screens?|music|enem(?:y|ies))\b)?");
    let add = re!(r"(?i)\b(?:add|build|creat|implement|introduc|generat|lay|plac|scatter|cut|carv|divid|get|becom|grow|populat|design|plan|stand)(?:e|es|s|ing|ting)?\b");
    for sentence in re!(r"[.;:!?]\s+|\n+").split(&all) {
        let named = land.captures_iter(sentence).find(|found| found.get(1).is_none());
        let Some((land, add)) = named.zip(add.find(sentence)) else { continue };
        if !re!(r"(?i)\b(?:never|not|no|read)\b").is_match(sentence) {
            return format!("\"{}\" with \"{}\" in one sentence", &land[0], add.as_str());
        }
    }
    String::new()
}

/// What is wrong with the machines the tag names, None when each says what it reads or a reason stands for them.
fn machines_fault(text: &str) -> Option<String> {
    let cited = FRAMEWORK_CHECKED.regex()?.captures_iter(text).find_map(|tag| {
        re!(r"(?is)\bmachines:(.*)$").captures(tag.get(1)?.as_str()).map(|found| jstext::trim(&found[1]).to_string())
    });
    let Some(machines) = cited.filter(|said| !said.is_empty()) else { return Some("nothing".to_string()) };
    let unfilled = |said: &str| said.contains('<');
    if re!(r"(?i)^none\b").is_match(&machines) {
        let reasoned = re!(r"(?i)^none\b[:\s-]*\S").is_match(&machines) && !unfilled(&machines);
        return (!reasoned).then(|| format!("\"{machines}\" (no reason given)"));
    }
    let entries = machines.split(';').map(jstext::trim).filter(|entry| !entry.is_empty());
    let mut silent = entries.filter(|entry| unfilled(entry) || !re!(r"(?i)^\S.*?\sreads\s+\S").is_match(entry));
    silent.next().map(|entry| format!("\"{entry}\" (says not what it reads)"))
}

/// The refusal of work that adds to world generation without its machines.
pub fn machines_block(root: &str, kit_root: &str, work: &Work, footer: &str) -> Option<String> {
    let why = Some(adds_generation(work)).filter(|why| !why.is_empty())?;
    let fault = machines_fault(work.text)?;
    crate_indexed_frameworks(root, kit_root).iter().find(|(_, index)| crate_names(index).iter().any(|name| name == MACHINES_CRATE))?;
    let lines = [
        format!("BLOCKED: this {} adds to world generation and does not say which machines it adds (KIT-T2686).", work.subject),
        format!("  matched: {why}"),
        format!("  machines: {fault}"),
        String::new(),
        "The framework's modular node system is rg-machines (rapid-game/rust/core/rg-machines): a machine type declares its knobs and its".to_string(),
        "typed input and output jacks, and cables join them, so which step depends on which can be seen and checked. rg-tool-world-editor".to_string(),
        "shows and edits that wiring. A step written as one more call in a hand-ordered function hides it. The crate index says \"machines\"".to_string(),
        "and \"jacks\", not \"node\" or \"graph\": read rapid-game/docs/MACHINES.md and q code machine --path rapid-game/rust/core/rg-machines -i.".to_string(),
        String::new(),
        "Fix: name in the tag each machine the work adds and what it reads through its input jacks (\"reads nothing\" for a source):".to_string(),
        "  [framework-checked: rg-machines, rg-worldgen; machines: terraces reads heights, roads; woods reads terraces]".to_string(),
        "or say why the work is no machine:".to_string(),
        "  [framework-checked: rg-worldgen; machines: none: <why>]".to_string(),
        "Work that only fixes, tests or draws existing generation needs neither: its description (a plan's first line) opens with that word.".to_string(),
        String::new(),
        footer.to_string(),
    ];
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_named_by_its_first_line() {
        assert_eq!(plan_headline("\n# Plan: fix the seams\n\nAdd nothing."), "fix the seams");
        assert_eq!(plan_headline("Cut the land"), "Cut the land");
        assert_eq!(plan_headline(" \n"), "");
    }

    #[test]
    fn only_whole_words_mark_work_on_what_is_there() {
        for headline in ["[Opus 5.6] Fix the doors", "Fixes for the doors", "Drawing the walls", "Verify the count", "Re-test it", "Moving the solver", "Research: walls against the framework"] {
            assert!(keeps_what_is_there(headline), "{headline}");
        }
        for headline in ["Portals on the land", "Countryside with farms", "Fix the doors and add a step", "Drawbridges", ""] {
            assert!(!keeps_what_is_there(headline), "{headline}");
        }
    }
}
