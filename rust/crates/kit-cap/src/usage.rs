//! What `cap --help` prints.

pub const ALL: &str = r#"usage: cap [--project <name>] [--done] [--not-dup <id,...>] [type] <text> | --file <path>   (or "<name>: <text>")
  cap bug login redirect loops after SSO      type = a classification key in the target's config.yml
  cap "form double-submits on slow network"   untyped — classified at triage
  cap --project hod feature graded roads      explicit target, wins over cwd
  cap "hod: roads are graded"                 leading name: prefix — same effect
  cap --done bug "fixed login crash"          resolved event -> .ai/resolved/, skips the triage queue
  cap topic [<slug>]                          show / set this session's topic (stamped on later captures)
  cap bug --not-dup KIT-T271 "…"              ids already checked: left out of the duplicate hints
A capture is never refused for a duplicate. "filed <id>" or "captured …" prints as soon as the item is written;
possible duplicates follow it, and then that line again, so it is the LAST line.A refusal's last line reads "cap: refused, nothing was written: <why>".
Routing precedence: --project, then a leading "<name>:", then the nearest .ai/ above the cwd,
then the unbounded catch-all store (a cwd with no .ai above it).
"#;
