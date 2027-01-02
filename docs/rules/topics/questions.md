# Decisions and questionnaires
before: A questionnaire, or a reply that waits on him
also: `q gates question`

## need-is-a-question
- **Anything you need from him is a questionnaire (KIT-D168; KIT-T1130, KIT-T1136, KIT-T1151; GG-D088).** "If you
  need something, that needs to be a questionnaire or it's a process failure." Never write that work waits on him
  ("waiting on you", "your call", "up to you", "open for Chris", "which one is it", "want me to", "let me know")
  without a questionnaire the same turn. The Stop gate `prose-ask` blocks such a closing reply when no
  questionnaire reached him that turn, files a process-failure ticket, and names the phrase: put it in an
  AskUserQuestion, summary first, recommended option first. Exempt: a subagent's report, his own question,
  quoted words, code and past-tense descriptions. Before sending, scan the closing reply for "your call", "your calls",
  "yours to decide" and "pending your decision" (KIT-T1459), and for "waiting for your", "waiting on your", "awaiting
  your" and "your sign-off" (KIT-T1887); turn each item that waits on him into an AskUserQuestion. A line that only
  describes a state names it without addressing him: "church and school sets are not in the signed bill", never
  "church and school sets are waiting for your sign-off". Scan also for "tell me", "let me know" and "report back to
  me" (KIT-T1887) about an agent: name who acts and drop the address, "the writer reports which view shows the rear",
  never "the writer will tell me which view shows the rear" (the gate reads that as a request to him). Dry-run a draft
  with `q gates reply --draft <file>` first.

## summary-above
Every decision put to the maintainer is a plain summary (what is being decided, what each option
does and costs, your recommendation), then an AskUserQuestion. No labels, no sentence shapes.
The summary is plain text in the message directly above the call (the same message, no tool call
between; every text block since the previous tool call counts; a re-ask needs its own) and NEVER
inside the questionnaire (RDG-D145; Chris: "The fucking summary does not go into the questionnaire."):
no question embeds or repeats the summary.

## stands-alone
**The dialog still makes sense alone (KIT-D182; Chris chose "Check before asking").** He may see only the dialog while it
is open, so each question line names what is being decided in plain words, and each option description says what that
option does on a real example (a named thing, a number, a quoted name, "for example", "such as"); never "see above",
"the summary" or "Option A". The `question-standalone` gate refuses a dialog that does not.

## whole-summary-again
A resend after a block repeats the whole summary (at least 40 words) directly above it; a one-line note does not count (KIT-T1465).
Claude Code can store prose written above a tool call as a short narration rewrite whatever the writer meant (KIT-T1747:
about 140 words stored as 63), and he sees only that copy; the self-sufficient dialog is the guarantee. A summary that is missing,
under 40 words or stored only as a narration copy is a process failure (KIT-D182): the after-the-call audit files it in the
kit store. Missing or short: re-ask. Narration copy only: restate the whole summary in the turn's closing reply (a message
with no tool call, stored whole) and say whether his answer still holds.

## dry-run-question
Dry-run a draft first: `q gates question --draft <file.json>` runs every questionnaire gate and prints
all failures and their fixes at once (KIT-T1451). `q gates question` prints every other requirement.

## name-the-speakers
In a questionnaire, name the parties "Chris" and "Claude", never you, your, yours, I, my, me, we, our or us, in the question text, option
labels and descriptions (RDG-D177, KIT-T1624); the summary above it and ordinary replies may use you and I. The question gate
`speaker-names` refuses it in a project whose store holds that decision.

## talk-first
- **A questionnaire is for a decision that has been talked through.** A floated idea
  or question ("should we maybe X?") is DISCUSSION: answer it, lay out trade-offs in
  prose, let it converge. An AskUserQuestion fired at an exploring maintainer is
  jumping the gun.

## ready-decision
- A READY decision — **choose, confirm, prioritize, or pick what's next** on a
  settled question — goes through **AskUserQuestion**, never prose, never a "status
  update" that buries choices in a list. (`/decide` automates this.)
- **Anti-prose-decision (hard rule):** a READY choice insinuated in prose — "your
  call", "want me to X?", "fold it in?" — is a BUG. Trivial or reversible: decide
  yourself and report. Genuinely the maintainer's: AskUserQuestion. Open discussion
  is exempt — there, prose questions ARE the medium.

## recommend-first
- **EVERY question carries a recommendation**: recommended option FIRST with
  `(Recommended)` prepended to the front of its LABEL (not the description).
  multiSelect: prepend it to each recommended option.

## batch-decisions
- Inside the signed bill, keep working between decisions; batch related decisions into one
  questionnaire.

## brainstorming
- **A brainstorming or clarifying-question flow stays open discussion until a question is a wait (KIT-T1230).**
  A skill that says "end with an open question and invite corrections" (superpowers:brainstorming) is satisfied by
  prose questions that ask for his view, with no closing line saying work waits on him. The moment the reply names
  a wait ("waiting on your answers", "before I scope X"), or a question is a ready choice with options, send an
  AskUserQuestion the same turn: summary first, recommended option first. A skill's wording never overrides this rule.
  A closing question that carries named options (A/B/C, numbered or bold-labelled items, "I'd pick X"), or opens
  "Which ...?" / "What do you want ...?", is that ready choice: an AskUserQuestion. The Stop gate `prose-ask` blocks it
  and files a process failure, in an unbounded session too (KIT-T1235). One exception (KIT-T1733): while the
  brainstorming skill is active, a question asking his view ("What do you want to be afraid of?") stands as discussion
  when the reply states no pick, has no lettered or numbered options and no wait; a "Which ...?" lead still blocks.
