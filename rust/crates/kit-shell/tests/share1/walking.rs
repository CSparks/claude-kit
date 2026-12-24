//! The readings of a command's words, leads, paths and the move-lines command.

use kit_shell::command_lead::{self, Operands, WalkOptions};
use kit_shell::command_leads::{self, CommandLead};
use kit_shell::git_subcommand::git_command;
use kit_shell::lead_command_walk::{self as walk, Call, Lead};
use kit_shell::runner_texts::{runner_texts, ssh_call, RunText};
use kit_shell::shell_segments::*;
use kit_shell::{backtick_span, data_command, js, lands_outside_repo, move_lines_args, move_lines_plan, shell_cwd};
use kit_shell::{source_path, substitution_unread, temp_variables};
use serde_json::{json, Map, Value};

use super::{each, Context};

fn is_lead_name(name: &str) -> bool {
    matches!(name, "git" | "rm" | "cp" | "mv" | "node" | "cargo" | "npm" | "del")
}

struct Hits;

impl Lead for Hits {
    type Hit = Value;

    fn is_lead(&self, name: &str, _rest: &[String]) -> bool {
        is_lead_name(name)
    }

    fn hits_of(&mut self, words: &[String], call: &Call) -> Vec<Value> {
        vec![json!({"words": words, "lead": call.lead, "text": call.text, "shell": call.shell})]
    }
}

fn runs(list: &[RunText]) -> Value {
    list.iter().map(|r| json!({"text": r.text, "shell": r.shell})).collect()
}

fn index(found: Option<usize>) -> Value {
    found.map_or(json!(-1), |i| json!(i))
}

fn git(words: &[String]) -> Value {
    let g = git_command(words.get(1..).unwrap_or_default());
    let config: Map<String, Value> = g.config.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    let options: Vec<Value> = g.options.iter().map(|o| json!({"flag": o.flag, "value": o.value})).collect();
    json!({"sub": g.sub, "args": g.args, "dir": g.dir, "config": config, "options": options})
}

fn temp(ctx: &Context, s: &str) -> Value {
    let named = |t: &str| {
        let upper = t.to_ascii_uppercase();
        upper.contains("TEMP") || upper.contains("TMP")
    };
    if !named(s) {
        return json!([]);
    }
    shell_tokens(s)
        .iter()
        .filter(|t| named(t))
        .map(|t| each(|shell| json!(temp_variables::expand_temp_variable(&dequoted(t), s, shell, &ctx.env))))
        .collect()
}

fn leads(list: Vec<CommandLead>) -> Value {
    list.into_iter().map(|l| json!({"tool": l.tool, "args": l.args})).collect()
}

fn move_args(ctx: &Context, s: &str) -> Value {
    let argv = shell_args(s);
    match move_lines_args::parse_move_lines_args(argv.get(1..).unwrap_or_default(), &ctx.repo, &ctx.env) {
        Ok(m) => {
            let specs: Vec<Value> = m.specs.iter().map(|p| json!({"ranges": p.ranges, "dest": p.dest})).collect();
            json!({"source": m.source, "specs": specs, "append": m.append, "dryRun": m.dry_run})
        }
        Err(message) => json!({"error": message}),
    }
}

pub fn answer(ctx: &Context, name: &str, s: &str) -> Option<Value> {
    let (env, root) = (&ctx.env, ctx.repo.as_str());
    Some(match name {
        "cdTarget" => json!([cd_target(s, env), to_path(s, env)]),
        "dataCommand" => json!([
            data_command::is_data_command(&shell_args(s)),
            data_command::is_inline_code(&shell_args(s)),
            data_command::is_data_command(&shell_tokens(s))
        ]),
        "tempVariable" => temp(ctx, s),
        "commandCwd" => each(|shell| {
            json!([
                shell_cwd::command_cwd(s, root, None, shell, env),
                shell_cwd::command_cwd(s, root, Some(1), shell, env),
                shell_cwd::missing_cd(s, 99, root, shell, env)
            ])
        }),
        "git" => git(&shell_tokens(s)),
        "commandName" => {
            let names: Vec<String> = shell_args(s).iter().map(|w| command_lead::command_name(w)).collect();
            json!([names, command_lead::from_command_word(s)])
        }
        "leadIndex" => {
            let words = shell_args(s);
            let ssh = |name: &str| name == "ssh";
            let operands = [Operands { name: "timeout", count: 1, flag_replaces: true }];
            let wide = WalkOptions { strict: true, operands: &operands, extra_wrapper: Some(&ssh) };
            json!([
                index(command_lead::lead_index(&words, |n, _| is_lead_name(n), &WalkOptions::default())),
                index(command_lead::command_word_index(&words, &WalkOptions::default())),
                index(command_lead::lead_index(&words, |n, _| is_lead_name(n), &wide))
            ])
        }
        "runnerTexts" => {
            let tokens = shell_tokens(s);
            let lead = tokens.first().map_or_else(String::new, |w| command_lead::command_name(w));
            let rest = tokens.get(1..).unwrap_or_default();
            let ssh = ssh_call(rest);
            let letters: Vec<String> = ssh.letters.iter().map(char::to_string).collect();
            json!([
                runs(&runner_texts(&lead, rest, "bash", false)),
                runs(&runner_texts(&lead, rest, "", true)),
                {"host": index(ssh.host), "letters": letters}
            ])
        }
        "unread" => json!(substitution_unread::unread_span(s)),
        "backtick" => {
            let (body, end) = backtick_span::backtick_span(&js::units(s), 0);
            json!({"body": js::string(&body), "end": end})
        }
        "withoutRedirects" => json!(walk::without_redirects(s)),
        "commandTokens" => json!([walk::command_tokens(s), walk::cleaned(&walk::command_tokens(s))]),
        "substitutions" => each(|shell| json!(walk::substitutions(s, shell))),
        "nested" => ["bash", "powershell"]
            .iter()
            .map(|shell| {
                let nested: Vec<Value> = walk::nested_segments(s, shell)
                    .iter()
                    .map(|n| json!({"text": n.text, "after": n.after, "shell": n.shell}))
                    .collect();
                json!([nested, runs(&walk::command_runs(s, shell))])
            })
            .collect(),
        "groupBodies" => each(|shell| json!(walk::group_bodies(s, shell))),
        "leadHits" => {
            ["bash", "powershell"].iter().map(|shell| json!(walk::lead_command_hits(s, shell, &mut Hits))).collect()
        }
        "commandLeads" => leads(command_leads::command_leads(s)),
        "blanked" => json!([
            command_leads::without_data_arguments(s),
            command_leads::without_data_segment_arguments(s),
            command_leads::without_inline_code(s),
            command_leads::data_blanked(s)
        ]),
        "lands" => shell_args(s)
            .iter()
            .map(|t| Value::Bool(lands_outside_repo::lands_outside_repo(t, root, root, env)))
            .collect(),
        "sourcePath" => shell_tokens(s)
            .iter()
            .map(|t| {
                json!([
                    source_path::is_source_path(t, env),
                    source_path::is_temp_path(t, env),
                    source_path::is_generated_path(t, env)
                ])
            })
            .collect(),
        "splitLines" => {
            let split = move_lines_plan::split_lines(s);
            json!({"lines": split.lines, "eol": split.eol, "trailing": split.trailing})
        }
        "ranges" => match move_lines_plan::parse_ranges(s) {
            Ok(ranges) => json!(ranges),
            Err(message) => json!({"error": message}),
        },
        "sortedDiff" => {
            let words: Vec<&str> = s.split(' ').collect();
            let lines: Vec<&str> = s.split('\n').collect();
            json!(move_lines_plan::sorted_diff(&words, &lines))
        }
        "moveArgs" => move_args(ctx, s),
        _ => return None,
    })
}
