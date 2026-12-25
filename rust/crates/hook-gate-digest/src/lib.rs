//! SessionStart after a compaction (hooks/gate-digest.mjs): the gate digest and the lesson ids the repo's framework
//! ledgers define. A startup, resume or clear prints nothing. The standing rules come in their own message
//! (hook-rules-start), so this prints none.

use std::collections::{BTreeMap, BTreeSet};

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::context::frameworks_dir;
use hook_dispatch_rules::gate_protocol::{gate_digest, Protocol};
use kit_store::frameworks::frameworks::frameworks_for;
use kit_store::frameworks::lessons::{ledger_files, lesson_ids};
use kit_store::tickets::gate_tokens::LESSONS_CHECKED;

pub const CHECK: &dyn Check = &GateDigest;

/// The shortest run of consecutive ids written as a range.
const MIN_RANGE: u32 = 3;

pub struct GateDigest;

impl Check for GateDigest {
    fn name(&self) -> &'static str {
        "gate-digest"
    }

    fn check_id(&self) -> &'static str {
        "digest"
    }

    fn run(&self, call: &Call) -> Verdict {
        if call.payload.text("source") != "compact" {
            return Ok(Answer::pass());
        }
        let mut lines = gate_digest(&Protocol { env: &call.env, kit_root: &call.kit_root, clock: call.clock });
        lines.extend(lessons_digest(&call.root(), &call.kit_root));
        Ok(Answer::pass().print(&format!("{}\n", lines.join("\n"))))
    }
}

/// `L-R01..14` for a run of one letter, each id alone for a run shorter than three; by letter, then number.
pub fn lesson_id_ranges(ids: &[String]) -> Vec<String> {
    let mut letters: BTreeMap<char, BTreeSet<u32>> = BTreeMap::new();
    for id in ids {
        let Some(rest) = id.strip_prefix("L-") else { continue };
        let mut chars = rest.chars();
        let letter = chars.next().filter(char::is_ascii_uppercase);
        if let (Some(letter), Ok(number)) = (letter, chars.as_str().parse()) {
            letters.entry(letter).or_default().insert(number);
        }
    }
    let mut out = Vec::new();
    for (letter, numbers) in letters {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for number in numbers {
            match runs.last_mut() {
                Some((_, end)) if number == *end + 1 => *end = number,
                _ => runs.push((number, number)),
            }
        }
        for (start, end) in runs {
            if end - start + 1 < MIN_RANGE {
                out.extend((start..=end).map(|n| format!("L-{letter}{n:02}")));
            } else {
                out.push(format!("L-{letter}{start:02}..{end:02}"));
            }
        }
    }
    out
}

fn lessons_digest(root: &str, kit_root: &str) -> Option<String> {
    let ids: Vec<String> = ledger_files(root, &frameworks_for(root, &frameworks_dir(kit_root))).iter().flat_map(|file| lesson_ids(file)).collect();
    (!ids.is_empty()).then(|| format!("lessons (rendering, perf, asset or streaming work cites ids): {}; tag {}", lesson_id_ranges(&ids).join(" "), LESSONS_CHECKED.form))
}
