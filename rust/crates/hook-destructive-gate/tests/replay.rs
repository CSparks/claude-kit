//! The list against the shell calls of this machine's transcripts. A command is read as data and never run, no repo is
//! asked and no file of it is touched: a match says the command is on the list, not that it would have lost anything.
//! `cargo test -p hook-destructive-gate --test replay -- --ignored --nocapture` writes the matches under the build folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use hook_destructive_gate::list::{listed, Found, Risk};
use hook_parity::{transcript_cases, transcripts_root};
use kit_base::Env;
use kit_shell::command_lead::from_command_word;
use kit_shell::shell_segments::{blind_segments, segments, shell_of_tool};
use serde_json::Value;

fn files_under(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, found);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            found.push(path);
        }
    }
}

/// Every different shell call with the folder it ran in.
fn every_call(root: &Path) -> BTreeSet<(String, String, String)> {
    let mut files = Vec::new();
    files_under(root, &mut files);
    let mut calls = BTreeSet::new();
    for file in files {
        let Ok(open) = fs::File::open(file) else { continue };
        for text in BufReader::new(open).lines().map_while(Result::ok).filter(|t| t.contains("\"tool_use\"")) {
            let Ok(line) = serde_json::from_str::<Value>(&text) else { continue };
            let cwd = line["cwd"].as_str().unwrap_or_default();
            for part in line["message"]["content"].as_array().into_iter().flatten() {
                let tool = part["name"].as_str().filter(|t| matches!(*t, "Bash" | "PowerShell"));
                if let (Some(tool), Some(command)) = (tool.filter(|_| part["type"] == "tool_use"), part["input"]["command"].as_str()) {
                    calls.insert((tool.to_string(), command.to_string(), cwd.to_string()));
                }
            }
        }
    }
    calls
}

/// A `checkout` with no `--` whose arguments name nothing on disk is a branch switch, which the gate lets pass.
fn switches_branch(found: &Found, cwd: &str) -> bool {
    let Risk::Checkout { args, paths: None } = &found.risk else { return false };
    let dir = Path::new(found.dir.as_deref().unwrap_or(cwd));
    !args.iter().any(|arg| arg.contains(['*', '?']) || dir.join(arg).exists())
}

/// Words that a command on the list holds, to find the calls the list did not match.
const HINTS: &[&str] = &["reset --hard", "clean -f", "push --force", "push -f", "stash drop", "stash clear"];

/// A delete whose every folder is temp or, below the recorded folder, throwaway needs no look at the disk to pass.
fn passes_by_path(found: &Found, cwd: &str, env: &Env) -> bool {
    let Risk::Folders(folders) = &found.risk else { return false };
    let slashed = |p: &str| p.replace('\\', "/").to_ascii_lowercase();
    let (temp, cwd) = (slashed(&env.temp_dir()), slashed(cwd));
    folders.iter().all(|folder| {
        let path = slashed(&folder.path);
        path.starts_with(&temp) || hook_destructive_gate::throwaway(path.strip_prefix(&cwd).unwrap_or(&path))
    })
}

/// The calls the splitter cannot read, which the gate lets pass, and among them those where the list matches a piece of
/// the line cut without regard to quoting. A piece may be quoted text: each is read by hand.
fn unread(calls: &BTreeSet<(String, String, String)>, env: &Env, mentions: &mut BTreeSet<String>) -> (usize, Vec<String>) {
    let mut ambiguous = 0;
    let mut held = Vec::new();
    for (tool, command, cwd) in calls {
        if !segments(command, shell_of_tool(tool)).ambiguous() {
            continue;
        }
        ambiguous += 1;
        // Every piece that names a listed command anywhere, for the reading by hand.
        for piece in blind_segments(command) {
            let text = piece.text.trim();
            let named = [
                "git reset", "git clean", "git checkout", "git restore", "stash drop", "stash clear", "git push", "git -C", "rm -r",
                "rm -f", "-Recurse", "rmdir",
            ];
            if named.iter().any(|word| text.contains(word)) {
                let lead: String = from_command_word(text).chars().take(150).collect();
                let shown: String = command.replace('\n', "\\n").chars().take(120).collect();
                mentions.insert(format!("{lead}\t{tool}\t{shown}"));
            }
        }
        for piece in blind_segments(command) {
            let text = piece.text.trim();
            let found = listed(text, tool, cwd, env);
            // A piece a stray quote leaves unreadable is read from its command word instead.
            let lead = from_command_word(text);
            let hinted = found.is_empty()
                && segments(text, shell_of_tool(tool)).ambiguous()
                && ["git ", "rm ", "Remove-Item ", "rmdir "].iter().any(|word| lead.starts_with(word))
                && ["reset --hard", "clean -", "checkout", "restore", "stash drop", "stash clear", "push", "rm -r", "rm -f", "-Recurse", "/s"]
                    .iter()
                    .any(|hint| lead.contains(hint));
            for name in found.iter().filter(|f| !switches_branch(f, cwd) && !passes_by_path(f, cwd, env)).map(|f| f.entry.name).chain(hinted.then_some("unreadable piece")) {
                let shown: String = command.replace('\n', "\\n").chars().take(200).collect();
                let part: String = text.chars().take(120).collect();
                held.push(format!("{name}\t{part}\t{tool}\t{shown}"));
            }
        }
    }
    held.sort();
    (ambiguous, held)
}

#[test]
#[ignore = "reads this machine's session transcripts"]
fn replay() {
    let env = Env::from_process();
    let root = transcripts_root(&env);
    let filtered = transcript_cases(&root, usize::MAX);
    let filtered_matches = filtered.iter().filter(|c| !listed(&c.command, &c.tool, ".", &env).is_empty()).count();
    let calls = every_call(&root);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut lines = Vec::new();
    let started = std::time::Instant::now();
    for (tool, command, cwd) in &calls {
        std::hint::black_box(listed(command, tool, cwd, &env));
    }
    println!("reading a command takes {:?} on average", started.elapsed() / calls.len().max(1) as u32);
    let mut unmatched = Vec::new();
    let mut switches = 0usize;
    for (tool, command, cwd) in &calls {
        let found_here = listed(command, tool, cwd, &env);
        if found_here.is_empty() && HINTS.iter().any(|hint| command.contains(hint)) {
            unmatched.push(command.replace('\n', "\\n").chars().take(260).collect::<String>());
        }
        switches += found_here.iter().filter(|f| switches_branch(f, cwd)).count();
        for found in found_here.iter().filter(|f| !switches_branch(f, cwd) && !passes_by_path(f, cwd, &env)) {
            *counts.entry(found.entry.name).or_default() += 1;
            let what = match &found.risk {
                Risk::Folders(folders) => folders.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(" | "),
                other => format!("{other:?}"),
            };
            let shown: String = command.replace('\n', "\\n").chars().take(260).collect();
            lines.push(format!("{}\t{what}\t{tool} in {cwd}\t{shown}", found.entry.name));
        }
    }
    lines.sort();
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("replay.tsv");
    fs::write(&out, lines.join("\n")).expect("the build folder is writable");
    println!("{} calls through hook-parity's filter, {filtered_matches} on the list", filtered.len());
    println!("{} different calls in all, {} matches: {counts:?}", calls.len(), lines.len());
    fs::write(out.with_file_name("unmatched.txt"), unmatched.join("\n")).expect("the build folder is writable");
    let mut mentions = BTreeSet::new();
    let (ambiguous, held) = unread(&calls, &env, &mut mentions);
    let mentions: Vec<String> = mentions.into_iter().collect();
    fs::write(out.with_file_name("ambiguous-mentions.tsv"), mentions.join("\n")).expect("the build folder is writable");
    fs::write(out.with_file_name("ambiguous.tsv"), held.join("\n")).expect("the build folder is writable");
    println!("{ambiguous} different calls are ambiguous to the splitter; {} of them may hold a listed command", held.len());
    println!("{switches} branch switches; {} calls hold a listed command's words and matched nothing", unmatched.len());
    println!("{}", out.display());
}
