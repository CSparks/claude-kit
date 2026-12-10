# Web UI overhaul: design

Status: awaiting Chris's approval of this document. Ticket: KIT-T1869. Date: 2026-12-09.
Visual reference: design v2 mockup, `.superpowers/brainstorm/74153-1796853736/content/web-ui-design-v2.html`
(local and gitignored; it renders live data from this machine's API, so it is not committed). This document is
self-sufficient for building; the mockup is the picture, not the source of truth.

## Intent

Chris dislikes the current web interface (`ui/`, served by `server/` on 127.0.0.1:4319). In his words: "Really not
liking the web interface. Project displays need to make the most of their screen real-estate." Questions and mentions
"need project specific filters" and belong on project screens; project screens are tabbed (Overview, Kanban,
Questions, Mentions, Settings); Overview is "the one that makes the absolute most of screen real-estate", "single
column stacked on mobile and a broad multi-column layout on desktop". After two days of mockups he approved design v2:
"This is good enough to replace the existing UI now."

## Goals

- One interface that works on a phone (390px) and a wide monitor, from one markup and one stylesheet.
- A project screen with five tabs; the Overview fills the window and leads the eye to what needs Chris.
- Navigation that separates "things that need me" (top bar) from "projects I am working in" (project tabs).
- Kanban cards that move between lanes by drag (wide) or by tapping lane buttons and a Move menu (narrow).
- Light, Dark and System themes; System is the default.

## Non-goals

- No change to the store, the CLI verbs or the API contract, except the one change "Server and data" names (recently
  closed tickets for the Done lane).
- No new data on screen that the API cannot give today (ages of waiting tickets, throughput, a dashboard strip).
- No redesign of the ticket detail page, the all-boards page or the global settings menu (see "Not designed").

## Anti-goals

- A second, parallel UI left alive beside the new one. The old one is replaced and deleted.
- Equal visual weight. If everything in the Overview grabs the eye the same, the design failed (Chris: "Everything
  carries the same eye grabbing capacity", "just short of a wall of text").
- Horizontal scrolling that hides a control (the lane buttons and project tabs both failed this on a phone).

## Constraints

- Stack stays: React 19, react-router-dom 6, Vite, per-component CSS files, no UI library.
- Trunk-based: work lands on `main` in small usable pieces; no branches, no parallel app.
- The repo is public: no real project text (ticket titles, questions) in committed fixtures.
- Proof is numeric. `server/tabs.test.mjs` renders every view in a headless browser; it is updated, not dropped.
  Screenshots are critique only.
- Existing behavior kept: project deep links, the pinned-project storage key, `/p/:key/t/:id` ticket links.

## Approaches considered

- **A. Shell first, then one screen at a time (chosen).** Land the new top bar, tab bar, theme and project head with
  the existing pages inside; then replace each page. Every landing is usable and testable; the old UI shrinks until
  it is gone. Fits "replace the existing UI" and the trunk rule.
- **B. One big replacement landing.** Rebuild everything, land once. Rejected: nothing for Chris to try for days, one
  huge diff, and the old tab test breaks until the end.
- **C. A second UI beside the old one (`ui2/`), switch at the end.** Rejected: two live surfaces, duplicated code, and
  Chris asked to replace, not add.

## The design

### 1. Navigation

- **Top bar (dark):** brand, then three badged call-to-attention links: Waiting (tickets waiting on Chris), Questions
  (unseen answers, else open count), Mentions (unread). Right side: the user chip, which holds the theme choice.
  Amber is used for these badges and nowhere else outside the Waiting on you panel.
- **Project tab bar** below it: one tab per open project: color dot, name, review count, a pin button, a close (X)
  button, then a `+ Project` button. The projects dropdown from the old UI is removed.
- **Opening a tab:** opening any item from the top bar's pages, or choosing a project from `+ Project`, opens that
  project's tab. The active route's project is always open (a deep link opens its tab).
- **Pin and close are separate actions.** Pin keeps a tab after a browser refresh (stored in the existing pinned-project
  storage). Close removes the tab now; a pinned tab comes back after a refresh. To remove a pinned tab for good,
  unpin it, then close it. Unpinned open tabs live in memory only and vanish on refresh. Unpinned names are italic.
  Pinned tabs sort first. Closing the active tab activates its neighbor; closing the last tab goes to Home.
- `+ Project` opens a find-a-project list directly under the button, clamped inside the screen. Rows show pin marks
  and counts; counts are quiet (grey), not amber.
- **Phone (container width 640px and below):** the tab bar is replaced by one switcher button (current project, "N open",
  chevron). It opens a sheet: open projects as 52px rows with pin and close buttons (44px targets), then "Add a
  project" with a find box and the rest of the projects. Pin and close keep the sheet open; choosing a project
  closes it. Tablet and wider keep the tab bar; the bar keeps its scroll across renders and keeps the active tab
  clear of the right-pinned `+ Project` button.

### 2. Project screen

Project head: name, key chip, five page tabs (Overview, Kanban with open count, Questions with open count, Mentions
with unread count, Settings), and a New ticket button (icon only on a phone). The page tabs are sub-routes:
`/p/:key` (Overview), `/p/:key/kanban`, `/p/:key/questions`, `/p/:key/mentions`, `/p/:key/settings`. The old
`/p/:key/settings` URL stays valid. Each project has a stable hue derived from its key (tab dot, active tab edge).

### 3. Overview (the screen Chris cared most about)

- **Summary line:** "N open", a thin bar whose only colored segment is Waiting on you (amber), and
  "X in progress · Y to do". No stat blocks.
- **Five panels:** Waiting on you (tickets in review), Questions (open or with an unseen answer), Mentions (unread),
  In progress, Up next.
- **Hierarchy:** Waiting on you is the one lit, raised panel (18px title, amber count pill, ink 14.5px titles, soft
  shadow). The other four are quiet outlined panels (13.5px dim titles, dim row text, no fill).
- **Rows are one line:** marker, short label (ticket id in the mono face, or `@author`), title cut to the width, an
  age where useful. No type chips, no milestones, no second line. A priority marker shows only in the lead panel:
  critical red, high grey, others none. Question and mention rows show a dark dot when new, never amber.
- **Layout:** below 900px one column in the order Waiting on you, Questions, Mentions, In progress, Up next (lead
  panel 8 rows, others 4, then "See all N in Kanban/questions/mentions"). At 900px and wider the grid fills the window
  height with equal-height tiles and each list scrolls on its own: 900 to 1249 is two columns (1.5fr, 1fr) in three
  equal rows (Waiting on you spans two); 1250 and wider is three columns (1.7fr, 1fr, 1fr) in two equal rows
  (Waiting on you spans both rows). Chris: "it's fine to just let the tiles fill the view."
- Dropped on purpose: a Recent activity panel, a dashboard strip above the panels.

### 4. Kanban

- Lanes map to statuses: To do (`todo`), In progress (`doing`), Waiting on you (`review`), Done (`done`). Wide: four
  columns, each scrolls. Narrow: four equal lane buttons (label and count) pinned at the top of the scroll area; one
  lane's cards shown at a time. The old row that scrolled sideways hid Done.
- A type filter (All, bug, feature, tech-debt) and a find box sit above.
- **Lanes are the standard four only** (builder-check call). Every project is assumed to use todo, doing, review, done;
  other statuses (for example `superseded`) are not on the board, and a project with a custom flow is out of scope.
  Cards in each lane sort by priority (critical first), then ticket id; the Overview panels use the same order.
- **Done is a short-lived record of what just closed.** Chris: "closing should be automated on a timer to disappear
  it from the view after a certain amount of time ... Like, hours, maybe even a day after closing." The Done lane
  shows tickets closed within the last 24 hours (Claude's reading of that window; one constant, flagged for UAT),
  newest first, each with "closed 3h ago". A card disappears from the board when its 24 hours pass. There is no
  separate timer or scheduler (Chris: "The closing ticket process can be part of the cache/update churn"): the
  server works out "closed in the window" at read time from the cache it already refreshes, and the UI's normal
  refresh makes the card drop off.
  This is a standing rule for the whole build (Chris: "Anything like that should be tied to code we're already
  running regularly so that they can just opportunistically run maintenance."): any housekeeping the web UI or
  server needs (ageing off cards, clearing stale state) rides on code that already runs on a schedule or on every
  read, never on a new timer, job or scheduler. An empty lane says "Nothing closed in the last day". Done accepts no drops and its
  cards are not draggable (Chris's decision, below): closing stays in chat and the CLI. This needs a server change:
  see "Server and data".
- **Moving a card:** drag it onto a column (wide) or onto a lane button (narrow, mouse or long-press touch); a Move
  button on each card opens the lane list as the fallback. The write goes to the server at once. While it runs the
  card shows in its new lane; if the server refuses, the card snaps back and the toast shows the server's message
  verbatim. A successful move shows a short toast ("<id> moved to <lane>", 4 seconds). Counts and the Overview follow.
  A backward drag (to an earlier lane) first opens a small dialog asking for the reason; Cancel snaps the card back.
  There is no Undo: the server treats an undo of a forward move as a backward move that needs its own reason, and the
  first move has already written history. Reversing is dragging back. (The mockup's Undo toast is dropped.)
  A move to To do is refused by the server when the ticket has recorded landed commits; the UI shows that message
  and sends no `remaining` input.
- Card styling is not yet restyled in the mockup (colored edges and type chips on every card). Apply the Overview's
  attention rules (neutral chips, edge for critical and high only) and let Chris judge it at UAT.

### 5. Questions and Mentions

- Project tabs show the same two screens scoped to the project; the top bar's Questions and Mentions open the
  cross-project versions with a project filter (Chris: "need project specific filters"). One component serves both,
  with the project filter fixed in a tab and free on the top bar pages. (Builder's call; the mockup shows only the
  project-scoped screens.)
- Questions: two panes on wide screens (list left, thread right), inline thread on narrow. Filters: All, Open, New
  answers, Answered. Mentions: card grid, filters All and Unread, Mark all read.

### 6. Settings tab

Display title (existing rename), Project tab (the pin switch), ticket types, priorities, identity. Cards in a grid
(1, 2 or 3 columns by width).

### 7. Home

The Waiting link opens Home: the cross-project waiting board as masonry columns (340px each), one panel per project
with its waiting items; each panel opens the project's tab.

### 8. Theme

Light, Dark and System in the user chip menu; System follows `prefers-color-scheme` live and is the default. The
choice is stored in the browser.

### 9. Visual tokens

- Fonts: Hanken Grotesk (text), JetBrains Mono (ids). Bundle them with the app, not from a font CDN (builder's call).
- Light: ground #E3E8ED, panel #F7F9FB, panel2 #EBEFF3, ink #0F1923, dim #566474, line #D2D9E1.
  Dark: ground #080F16, panel #111B26, panel2 #0E1721, ink #E5ECF3, dim #8697AA, line #223141.
  Bar #0C1620 (light) and #050A0F (dark). Status: lamp/amber #F2A900 (needs Chris only), doing #2D6BFF,
  done #2E9C6D, todo #8795A5, critical #D8453B.
- Breakpoints are container widths on the app root (`container: app / inline-size`): 640 (phone switcher), 900
  (two columns, fill height), 1250 (three columns). Written once, so a test can render any width.
- Targets: 44px on touch for pin, close and lane controls. No control may sit behind a horizontal scroll.

## Server and data (found in recon, 2026-12-09)

- Project filters exist: `GET /api/questions?project=` and `GET /api/mentions?project=`; `POST /api/mentions/ack-all`
  takes a project. Display-title rename is `PATCH /api/projects/:key`. Pins live in the browser.
- Moving a card calls `POST /api/projects/:key/tickets/:id/status` (`server/services/writes.mjs`, `setTicketStatus`).
  It enforces three rules the mockup did not model:
  1. A backward move (earlier in the project's flow) is rejected unless it carries a comment saying what to change.
  2. Moving a ticket into its closing status needs a test artifact or a `[no-test: ...]` note, else it returns 422.
  3. `done` in a project that requires sign-off is refused with 403: the API acts as an agent on purpose, so the
     maintainer's close stays the maintainer's.
  4. Moving to To do a ticket that has recorded landed commits throws unless a `remaining` value is given; the
     status endpoint never passes one, so it returns 400.
  The UI must show the server's message when a move is refused and put the card back.
- The ticket list endpoint has no dates and returns no archived tickets (`fetchTickets` filters archived out;
  `setStatus` archives a ticket as it reaches `done`), so today the Done lane could never hold a card. **Required server
  change (the one exception to the no-API-change non-goal):** the project ticket list also returns tickets closed
  within a requested window (24 hours from the UI), each with a `closedAt` timestamp taken from the ticket's recorded
  close event, and nothing older. The Overview still shows no ages. The list does not expose a project's
  configured flow.
- The tab bar and project head counts (open questions, unread mentions) are not on `/api/projects`: fetch them once
  per open project. The questions filter takes the project's folder name, not its key.

## Decisions

Chris decided (2026-12-09, questionnaire): **closing stays out of the web UI.** The Done lane accepts no drops; cards
move between To do, In progress and Waiting on you only. The human-only close guard in KIT-D044 (web UI and API
architecture) stands. Rejected: closing as Chris through a new server path, and letting Done take drops that the
server refuses in projects needing his close.

Chris decided (2026-12-09, in conversation): **recently closed tickets show on the Done lane and age off by
themselves**, "hours, maybe even a day after closing". Claude set the window at 24 hours.

Settled by the builder check, as Claude's calls (reversible, flagged for UAT): standard four lanes only; a reason
dialog on a backward drag; no Undo toast (the server treats an undo as a backward move needing its own reason);
cards and panels sorted by priority then ticket id; tab and head counts fetched per open project.

## Not designed

Ticket detail page, all-boards page, global settings menu (it will hold the theme choice), and the cross-project
Questions and Mentions pages beyond "same component, project filter free". They move into the new shell restyled to
the tokens above, not redesigned. Chris reviews them at UAT; any real redesign is a follow-up request.

## Left to the builder

Component and file split; state container for tabs (keep the existing `useTabs` and `pinnedStore` seams or replace
them); route table details and redirects for old URLs; font bundling; touch-drag implementation if the browser's
long-press drag is unreliable; focus and keyboard behavior; the unit tests for tab state, theme resolution and move
rules.

## Proof

- Pure logic (tab open, pin, close and refresh; theme resolution; move-rule outcomes) is node-tested.
- `server/tabs.test.mjs` (headless browser) renders every view at 390 and 1500 wide and asserts: no horizontal
  overflow, the active tab and `+ Project` visible, every lane control inside the screen, project names shown not
  project codes. It is updated for the new tab model. The helper `server/browser-dom.mjs` fixes the viewport at
  1280x900 and discards what an action returns; extending it to take a width and return measurements is part of the
  first landing.
- Screenshots are for critique at UAT only.

## Landing order (each lands usable)

1. Tokens, theme, top bar, tab bar and phone switcher, project head, routes; old pages inside.
2. Overview.
3. Kanban with moves, and the server change that lists tickets closed in the last 24 hours (with `closedAt`) for the
   Done lane.
4. Questions and Mentions (project tabs, then the top bar pages with the filter).
5. Settings tab and Home.
6. Restyle ticket detail, all boards and settings menu; delete the old components and CSS.
