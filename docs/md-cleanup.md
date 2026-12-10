# Markdown cleanup of store items (KIT-D188)

Every store item body (ticket, decision, question, note, epic, request) is markdown with paragraphs, headings and lists. A wall of
text is a defect. Three commands find the walls, check a reformat and write it; the reformat itself is an agent's job.

## The rule for "wall"

A body is a wall when it has a paragraph over **600 characters**, or a section over **800 characters** with no blank line, no list
and no heading in it. A paragraph is a blank-line-separated block; consecutive lines with no blank line between are one paragraph
(markdown joins them), and a list item counts as its own paragraph. The standard sections (`## Description`, `## Acceptance Criteria`,
`## Plan`, `## Notes`) divide a body into sections; History, fenced code, HTML comments and tables are not measured.

## 1. Census

```
node scripts/md-census.mjs <project|--all> [--out <file>]
```

`<project>` is a name in the machine registry (`road-generator`, `claude-kit` ...). It reads every item and writes
`target/md-census/<project|all>.json` (kit checkout, gitignored) and prints the counts per project and type.

The file holds `rule`, `projects` (per project: `total`, `walls`, `unstructured`, and `byType`) and `worklist`: one entry per wall,
worst first (`rank`, `id`, `project`, `type`, `archived`, `path`, `longestParagraph`, `chars`, `reasons`).

## 2. Reformat (an agent per batch)

Cut the worklist into batches of items by size: small ones (under about 8,000 characters) a batch of 10 to 20 per agent, one item at
a time for the rest. An item over about 30,000 characters (some tickets run to hundreds of thousands) is split by the agent into
chunks at blank lines or section boundaries, each chunk reformatted, then joined back in order into the one file.

Each agent, for each item in its batch:

1. `node scripts/md-apply.mjs <id> --extract <scratch>/<id>.md` writes the body (everything between the frontmatter and `## History`).
2. Reformat that file as markdown and save it as `<scratch>/<id>.new.md`. Change layout only:
   - paragraphs of a few sentences, a blank line between them;
   - `**Label:**` runs (`**Decision:**`, `**Maintainer:**`, `**Why:**`, `**Assistant-added:**`, `**Relates:**`) each on their own paragraph;
   - a bullet or numbered list where the text already enumerates ("(1) ... (2) ...", "Faults, each to fix:", "first, second, third");
   - a note entry (`Name 2026-11-13 (aside): ...`) as its own paragraph;
   - keep every `## ` heading, every `- [ ]`/`- [x]` line and every HTML comment as they are.
3. **Never** add, drop, reorder or reword a word, a number, a path or an id. Punctuation attached to a word stays, except a trailing
   comma or semicolon. **Never add, remove or move a backtick or a `**` bold marker**: do not put code quotes around a file path,
   crate or identifier. Do not summarise. When unsure, leave the text where it is.
4. `node scripts/md-apply.mjs <id> <scratch>/<id>.new.md` checks and writes. Add `--dry-run` to check only.

`md-apply` writes through `t edit --section Body` (frontmatter untouched, a History line `(edit) Body replaced`) only when, with
markdown markers, list enumerators (`(1)`, `1)`, `1.` at a line start) and whitespace stripped, the word sequence is identical, the
`## ` headings are the same, no checkbox changed and the number of backticks and of `**` markers is the same. Otherwise it exits 1 and
prints the problem and the first difference; the item is untouched. The agent fixes the file and applies again, or reports the id as
unfixable. After a write it hydrates the cache file the running web server reads (the server's lease, `claude-kit-web/server.json`,
names it; with no server it is this process's default file), reads the item's row back and compares it with the file, and for a
ticket waits until the server's own answer is newer than the write (the server keeps saved answers a few seconds). When any step
fails the write stays, stderr carries a `!!! <id> WAS WRITTEN BUT THE WEB UI DOES NOT SHOW IT !!!` report with the repair command
(`node scripts/hydrate-db.mjs --db <file>`) and the exit code is 3. A batch driver treats exit 3 as a failed item.

The id's project is found from its key (`RDG-` ...); pass `--project <name>` when two projects share a key.

## 3. Check

Run the census again: the batch's items drop out of the worklist. Items that stay are the ones an agent could not fix or whose
remaining paragraph is still over 600 characters; send them back with the paragraph length.

## Repair: items a cleanup damaged

```
node scripts/md-repair.mjs <project> [--since <YYYY-MM-DD>] [--out <dir>]
```

For every item whose History holds an `(edit) ... replaced` line since `--since`, it compares the body's backtick count with the
newest earlier version in the store's git history (one `git log -n 3` page at a time, for that file only; about two minutes for a
project of 500 items). For each item whose count differs it prints the id and both counts and writes the earlier body to
`target/md-repair/<id>.orig.md`, ready for a new reformat pass: reformat that file, then
`node scripts/md-apply.mjs <id> <new file> --against target/md-repair/<id>.orig.md`, which checks the new body against the earlier
one (words, backticks, bold markers) instead of the damaged current body. `md-repair` itself writes no store file. Text a person added
after the earlier version and before the cleanup counts as a difference too; read the counts before restoring.

## Another project

Same commands with another registry name, or `--all`. Dispatch the same agent brief per batch; nothing in it is project specific.

## New text

`t notes` appends each entry as its own paragraph (a blank line after the one before) and `t decide` puts each bold label on its own
paragraph, so entries written from now on are not walls.
