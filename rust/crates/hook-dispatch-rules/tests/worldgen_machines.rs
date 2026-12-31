//! KIT-T2686: a brief that adds steps to world generation names the rg-machines machines it adds and what each reads, or
//! why the work is no machine. One that fixes, tests or draws existing generation passes unasked.

mod common;

use common::{fixture, kit_root, Checkout};
use hook_dispatch_rules::dispatch_framework::framework_block;
use hook_dispatch_rules::gate_protocol::{gate_text, Protocol};
use hook_dispatch_rules::Dispatch;
use kit_base::clock::Clock;
use kit_store::cache::testing::hydrated;
use serde_json::json;

const CITED: &str = "[framework-checked: rg-worldgen]";
const FORM: &str = "machines: terraces reads heights, roads; woods reads terraces";
const INDEX: &str = "| crate | purpose |\n|---|---|\n| `rg-machines` | machine types with typed jacks |\n| `rg-worldgen` | world generation |\n| `rg-meshkit` | meshes |\n";

fn game(name: &str) -> Checkout {
    let game = fixture(name);
    game.write("rapid-game/docs/CRATES.md", INDEX);
    game
}

fn judge(game: &Checkout, description: &str, prompt: &str) -> Option<String> {
    let input = json!({ "subagent_type": "claude-kit:implementer", "description": description, "model": "opus", "prompt": prompt });
    framework_block(&Dispatch { root: &game.root, input: &input, prompt, env: &hydrated(&game.root), kit_root: &kit_root() }, "F")
}

#[test]
fn a_new_step_with_crate_names_alone_is_refused_with_the_exact_form() {
    let game = game("machines-hit");
    for (description, prompt) in [
        ("[Opus 5.6] Cut land into segments with storeys", format!("[job: build] {CITED} Tests first.")),
        ("[Opus 5.6] Plan the directed overworld", format!("[job: plan] {CITED} Read sources only.")),
        ("[Opus 5.6] Things in clusters", "[job: build] [framework-checked: rg-meshkit] Plants on the open world stand in composed groups.".to_string()),
        ("[Opus 5.6] Hills", "[job: greenfield] [paths: rapid-game/rust/world/generation/rg-worldgen/src/hills.rs] Rolling ones.".to_string()),
        ("[Opus 5.6] Fix the seams and add a terrace step", format!("[job: build] {CITED} Both.")),
        ("[Opus 5.6] Portals between the places", format!("[job: build] {CITED} One each.")),
    ] {
        let refusal = judge(&game, description, &prompt).unwrap_or_else(|| panic!("{description} passed"));
        for said in [FORM, "machines: none: <why>", "rg-machines", "rg-tool-world-editor", "jacks"] {
            assert!(refusal.contains(said), "{said}: {refusal}");
        }
        assert!(refusal.ends_with('F'), "{refusal}");
    }
}

#[test]
fn machines_with_what_each_reads_or_a_reason_pass() {
    let game = game("machines-named");
    for machines in [FORM, "machines: relief reads nothing", "machines: none: it only moves a table to data"] {
        let prompt = format!("[job: build] [framework-checked: rg-worldgen, rg-machines; {machines}] Tests first.");
        assert_eq!(judge(&game, "[Opus 5.6] Cut land into segments", &prompt), None, "{machines}");
    }
}

#[test]
fn a_machine_that_says_nothing_of_its_reads_is_named_in_the_refusal() {
    let game = game("machines-half");
    for (machines, shown) in [
        ("terraces reads heights; woods", "\"woods\""),
        ("none", "\"none\""),
        ("none: <why>", "\"none: <why>\""),
        ("terraces reads", "\"terraces reads\""),
        ("", "machines: nothing"),
    ] {
        let prompt = format!("[job: build] [framework-checked: rg-worldgen; machines: {machines}] Tests first.");
        let refusal = judge(&game, "[Opus 5.6] Cut land into segments", &prompt).unwrap_or_else(|| panic!("{machines:?} passed"));
        assert!(refusal.contains(shown), "{machines:?}: {refusal}");
    }
}

#[test]
fn work_that_adds_no_step_passes_unasked() {
    let game = game("machines-miss");
    for (description, prompt) in [
        ("[Opus 5.6] Fix the generated dungeons", format!("[job: build] {CITED} The doors of the overworld get lost.")),
        ("[Sonnet 5.6] Count where the first high way fits", format!("[job: build] {CITED} One test.")),
        ("[Opus 5.6] Draw the terraces with softer lines", format!("[job: build] {CITED} Only the shader.")),
        ("[Opus 5.6] Terraces two high", format!("[job: fix] {CITED} The overworld gets a wrong step.")),
        ("[Opus 5.6] Terraces", format!("[job: build] {CITED} [read-only: a survey] Look at the overworld plan.")),
        ("[Opus 5.6] Bigger health bars", "[job: build] [framework-checked: rg-meshkit] Add a bar over each enemy of the overworld map.".to_string()),
        ("[Opus 5.6] Bumper attacks", "[job: build] Add six attacks. The open world does not change.".to_string()),
    ] {
        assert_eq!(judge(&game, description, &prompt), None, "{description}");
    }
}

#[test]
fn a_framework_without_the_machines_crate_asks_nothing() {
    let game = fixture("machines-other-framework");
    game.write("rapid-game/docs/CRATES.md", "| crate | purpose |\n|---|---|\n| `rg-worldgen` | world generation |\n");
    assert_eq!(judge(&game, "[Opus 5.6] Hills", &format!("[job: build] {CITED} Add hills to the overworld.")), None);
}

#[test]
fn the_printed_gates_carry_the_form() {
    let root = kit_root();
    let env = kit_base::Env::from_process();
    let protocol = Protocol { env: &env, kit_root: &root, clock: Clock::fixed(0, 0) };
    for gate in ["agent", "plan"] {
        let text = gate_text(&protocol, gate, None).expect("a readable table").expect("a known gate");
        assert!(text.contains(FORM), "{gate}");
    }
}
