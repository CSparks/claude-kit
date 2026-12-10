# Web UI Overhaul Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the web UI in `ui/` with the approved design v2: a dark top bar, project tabs with a phone switcher, a five-tab project screen (Overview, Kanban, Questions, Mentions, Settings), a Done lane that holds tickets closed in the last 24 hours, and Light, Dark and System themes. It lands in six usable pieces on `main`.

**Architecture:** Shell first (spec "Approaches considered", A). Landing 1 puts the new chrome (tokens, theme, top bar, tab bar, switcher, project head, sub-routes) around the existing pages. Landings 2 to 5 replace one screen each. Landing 6 restyles the pages the design does not redesign and deletes the old components and CSS. Pure logic (tab state, theme, lanes, move outcomes, sorting, Overview panels) lives in plain `.mjs` modules with a `.d.ts` beside each, the `ui/src/lib/chips.mjs` pattern, so node can test them without a UI test runner. Layout is proven in a real headless browser through `server/browser-dom.mjs`, which this plan extends to set the width and return measurements. The one server change is a read-time "closed in the last N hours" listing on the existing ticket endpoint.

**Tech Stack:** React 19, react-router-dom 6, Vite 7, TypeScript 5.9 (`erasableSyntaxOnly`), per-component CSS with container queries; Express 4 server; node:test; headless Edge/Chrome over the DevTools socket; fonts from `@fontsource-variable/hanken-grotesk` and `@fontsource-variable/jetbrains-mono` (both 5.3.1, OFL-1.1; names checked with `npm view`).

**Spec:** `docs/superpowers/specs/2026-12-09-web-ui-overhaul-design.md` (approved 2026-12-09). Visual reference, local and gitignored: `.superpowers/brainstorm/74153-1796853736/content/` (`kit.css`, `panels.css`, `proto-core.js`, `proto-overview.js`, `proto-drag.js`, `proto-switcher.js`, `proto-pages.js`). The copy under `14574-1796834152/content/` is byte-identical. The mockup holds real project text: cite selectors and values only, never copy text from it.

## Global Constraints

- Stack stays: React 19, react-router-dom 6, Vite, per-component CSS files, no UI library. The only new dependencies are the two font packages.
- Fonts: Hanken Grotesk (text) and JetBrains Mono (ids), bundled with the app, never from a font CDN.
- Light: ground #E3E8ED, panel #F7F9FB, panel2 #EBEFF3, ink #0F1923, dim #566474, line #D2D9E1. Dark: ground #080F16, panel #111B26, panel2 #0E1721, ink #E5ECF3, dim #8697AA, line #223141. Bar #0C1620 (light) and #050A0F (dark). Status: lamp/amber #F2A900, doing #2D6BFF, done #2E9C6D, todo #8795A5, critical #D8453B. Bar ink #E8EEF4, bar dim #8CA0B4, lamp ink #2A1D00 (`kit.css` `html{}`).
- Amber (`--lamp`) appears only in the top bar badges, inside the Waiting on you panel, in the Overview summary bar's Waiting on you segment (spec §3), and on the Kanban Waiting on you lane marker (a plan choice; see the questions). Everywhere else a "new" or "unread" mark is ink or dim. `amberOutside` (Task 1) checks this on every view in Task 16.
- Breakpoints are container widths on the app root (`container: app / inline-size`): 640 (phone switcher), 900 (two columns, fill height), 1250 (three columns). The values are documented once at the top of `ui/src/styles/tokens.css` and used only in `@container app (...)` rules.
- Touch targets: 44px for pin, close and lane controls. No control may sit behind a horizontal scroll (the project tab bar at tablet width is the spec's one exception, and it keeps the active tab and `+ Project` in view).
- Projects are shown by their proper names (`displayName`, or the label from the server), never by their letter code, which appears only inside a ticket id (KIT-D186). Every browser test runs the existing `noCodes` check on the text it reads.
- No new timer, job, scheduler or polling interval for housekeeping (KIT-D187). Data reloads on mount, on window `focus`, after a write, and on the existing `PROJECTS_CHANGED_EVENT` / `MENTIONS_CHANGED_EVENT`. No `setInterval` anywhere in `ui/src`. Toast dismissal (4 s) and the existing seen-dwell are UI timeouts, not housekeeping.
- Kept behavior: project deep links, the pinned-project storage key `kit:pinned-project-tabs`, `/p/:key/t/:id` ticket links, `/p/:key/settings`.
- The server API does not change except Task 8 (an optional `closedWithinHours` query on the ticket list). The default ticket list response stays identical (`server/server.test.mjs` asserts exact ids).
- The server's move refusals reach Chris verbatim: 422 `send_back_needs_comment`, 422 `evidence_floor`, 403 `human_only`, 400 for a move to To do of a ticket with landed commits. The UI never sends `remaining`.
- The questions filter takes the project folder name (`ProjectSummary.name`); the mentions filter takes the project key.
- Public repo: test fixtures use invented text only.
- Code comments follow the kit rule: what the block does, concise, no history, no "was/now", no dated stamps; a bare ticket or decision id at most.
- Files stay small (warn 300 lines, block 600): one component per file, folders by concern (`ui/src/shell/`, `ui/src/screens/<screen>/`).
- Search with `q code`, `q sym`, `q file`; never grep or rg. Read one named file with the Read tool.
- Tests: targeted files only (each task names its own); never the whole suite. Write output to a file in the scratchpad, then Read the file.
- Run convention, used by every step below:
  - **"Build"**: `npm run ui:build > "$SCRATCH/ui-build.out" 2>&1`. Pass: exit 0 and the last line `ui/dist built and fingerprinted`.
  - **"Run `<file>`"**: `node --test <file> > "$SCRATCH/<file base name>.out" 2>&1`. Pass: `# fail 0`. Expected fail: `# fail N` with the new test names among the `not ok` lines.
  - **"Check the build"**: Run `scripts/ui-dist.test.mjs`, which proves the committed `ui/dist` matches its sources. It is the last run step of every landing.
- Every task that changes `ui/` ends with `npm run ui:build` (root script; runs `tsc -b`, `vite build`, writes `ui/dist/sources.sha`) and commits `ui/dist` (added and removed hashed assets) with the source, so `main` always serves its own sources.
- Commits: stage explicit paths; message cites `implements KIT-T1869`; the message file is `<scratchpad>/commit-KIT-T1869-<six random characters>.txt`; end with the attribution line from the session's reminder.
- UI pure-logic modules are `.mjs` with a `.d.ts` beside them; TS imports them extensionless (`import { x } from '../lib/tabState'`), as `Chip.tsx` imports `chips`. Inside `.mjs` modules, imports of other `.mjs` modules carry the `.mjs` extension so node can run them.

## Review Focus

1. **Many open tabs at 641 to 900 px.** With six or more tabs the bar scrolls; the active tab must stay fully clear of the sticky `+ Project` button after any render, and a close must not leave the bar scrolled into blank space. Pinned in Task 4 (`tabs.test.mjs`: "the active tab stays clear of + Project at 760 wide with six tabs open" and "closing the last tab at 760 leaves no blank run at the end of the bar").
2. **Five page tabs at 390 px.** The mockup's `.ptabs` scrolls sideways, which the spec forbids. The tabs must share the width with labels and counts readable. Pinned in Task 5 (`tabs.test.mjs`: "every page tab is inside the screen at 390").
3. **A refused move.** In a sign-off project (`uat: required`) the closing status is `review`, so a drag into Waiting on you without evidence returns 422. A move to To do of a ticket with landed commits returns 400. The card must snap back and the toast must carry the server's words. Pinned in Task 10 (`ui-kanban.test.mjs`: "a refused move snaps back and shows the server's message").
4. **An empty, missing or broken project.** A project with no tickets must show a 0-open summary and "Nothing here" panels, never NaN or a blank screen. A pinned project that no longer exists must show "Project not found" in its tab and head. A store with a broken ticket file must still show its name. Pinned in Task 5 ("a gone project says so in tab and head") and Task 7 ("an empty project's Overview").
5. **Done-window edges.** A ticket reopened after a close must sit in its open lane, not Done. A `done` ticket with no recorded close event must not appear. A close exactly 24 hours ago is in the window; one minute older is out. A ticket closed twice uses its latest close. Pinned in Task 8 (`closed-tickets.test.mjs`).

---

## File map

| Path | Responsibility | Task |
|---|---|---|
| `server/browser-dom.mjs` (modify) | width/height, awaited actions, returned values, `measure`; `renderWidths` | 1 |
| `server/page-actions.mjs` (create) | in-page action expressions: click, clickText, typeInto, dragTo, waitForText | 1 |
| `server/layout-probe.mjs` (create) | `layoutProbe(selectors)` expression + node-side layout assertions | 1 |
| `server/ui-fixture.mjs` (create) | writes a throwaway multi-project store for browser tests | 3 |
| `ui/src/lib/tabState.mjs` + `.d.ts` | open/pin/close/refresh rules | 2 |
| `ui/src/lib/theme.mjs` + `.d.ts` | theme choice parsing and resolution | 2 |
| `ui/src/lib/projectHue.mjs` + `.d.ts` | stable hue from a project key | 2 |
| `ui/src/styles/tokens.css` | design tokens, both themes, breakpoints, old-token aliases until Task 16 | 3 |
| `ui/src/lib/useTheme.ts` | applies the theme to `<html data-theme>` and follows the system live | 3 |
| `ui/src/shell/AppShell.tsx` + `.css` | app root (container), top bar, tabs, body, toast host | 3 |
| `ui/src/shell/TopBar.tsx` + `.css`, `UserMenu.tsx` | brand, Waiting/Questions/Mentions badges, user chip with theme | 3 |
| `ui/src/shell/tabs/TabsProvider.tsx` | tab state context over `tabState.mjs` and `pinnedStore.ts` | 4 |
| `ui/src/shell/tabs/ProjectTabBar.tsx` + `.css`, `ProjectPicker.tsx` + `.css`, `PhoneSwitcher.tsx` + `.css`, `useKeepTabInView.ts` | tab bar, `+ Project` list, phone switcher and sheet | 4 |
| `ui/src/shell/useProjectCounts.ts`, `useWaitingCount.ts` | per-project question/mention counts, the Waiting badge | 3, 4 |
| `ui/src/shell/ProjectShell.tsx`, `ProjectHead.tsx` + `.css`, `useProject.ts` | project head, page tabs, `Outlet` context | 5 |
| `ui/src/shell/Toast.tsx` + `.css` | one toast at a time (`useToast`) | 5 |
| `ui/src/lib/overview.mjs` + `.d.ts` | Overview panel lists and summary | 6 |
| `ui/src/lib/lanes.mjs` + `.d.ts` | lanes, labels, card sort, move outcomes, Done window constant | 6, 9 |
| `ui/src/screens/overview/*` | Overview screen | 7 |
| `server/services/closed-window.mjs` (create), `cache-read.mjs`, `projects.mjs`, `routes/projects.mjs` (modify) | closed-in-window listing | 8 |
| `ui/src/screens/kanban/*` | Kanban screen, moves, reason dialog | 10 |
| `ui/src/screens/questions/*` | one Questions component, project fixed or free | 11 |
| `ui/src/screens/mentions/*` | one Mentions component, project fixed or free | 12 |
| `ui/src/screens/settings/*` | Settings tab | 13 |
| `ui/src/screens/home/*` | Home (cross-project waiting board) | 14 |

Removed over the landings: `components/nav/SettingsMenu.tsx` (Task 3); `components/nav/{NavBar,TabBar,SecondaryNav,ProjectSelector,MentionsTab,QuestionsTab}.tsx`, `useTabs.ts` and their CSS (Task 4); `pages/ProjectBoard.*` (Task 10); `pages/Questions.*` (Task 11); `pages/Mentions.*` (Task 12); `pages/ProjectSettings.*` (Task 13); `pages/WaitingBoard.*` (Task 14); `components/KanbanBoard.*`, `components/Badge.*` if unused, old token aliases, `App.css` leftovers (Task 16).

---

## Landing 1: tokens, theme, top bar, tabs, switcher, project head, routes

### Task 1: Browser helper takes a width and returns measurements

**Files:**
- Modify: `server/browser-dom.mjs:72-108`
- Create: `server/page-actions.mjs`, `server/layout-probe.mjs`
- Test: `server/browser-dom.test.mjs` (create)

**Interfaces:**
- Consumes: nothing new.
- Produces:
  - `renderPage(browser, url, { until, beforeLoad, actions = [], limitMs, shot, width = 1280, height = 900, colorScheme = 'light', measure })` returns `{ html: string, text: string, results: unknown[], measured: unknown }`.
    - `colorScheme` is applied before navigation with `Emulation.setEmulatedMedia({ features: [{ name: 'prefers-color-scheme', value }] })`, so a test never depends on the host's scheme.
    - A string action is evaluated with `returnByValue: true, awaitPromise: true`, and `results[i]` is its value. An object action `{ colorScheme: 'light' | 'dark' }` switches the emulated scheme mid-page instead; its result is `null`.
    - `measure` is an expression evaluated after the actions and the last read; `measured` is its value.
    - With no new options the call behaves as today, except that the scheme is pinned to light. Current importers: `tabs.test.mjs`, `questions-pages.test.mjs`, `questions.test.mjs`, `waiting-board.test.mjs`, `hang.test.mjs`, `test-server.mjs`.
  - `renderWidths(browser, url, widths: number[], { until, beforeLoad, actions, limitMs, height = 900, colorScheme, measure })` returns `Array<{ width, html, text, measured }>`. It runs one browser and one navigation.
    - The first width is set before navigation, and the actions run at that width.
    - Then for each width (the first included) it sets the device metrics, waits `SETTLE_MS`, reads and measures. That is one launch per view instead of one per width.
  - `page-actions.mjs`: `click(selector)`, `clickText(selector, text)`, `typeInto(selector, text)` (native value setter + `input` event, as `questions-pages.test.mjs:115` does inline), `dragTo(sourceSelector, targetSelector)` (dispatches `dragstart`, `dragenter`, `dragover`, `drop`, `dragend` with one shared `DataTransfer`), `waitForText(text, ms = 8000)` (a promise that resolves `true` when `document.body.innerText` includes `text`, else `false`). Each returns an expression string.
  - `layout-probe.mjs`: `layoutProbe(selectors: string[])` returns an expression whose value is `{ viewport: number, viewportHeight: number, scrollWidth: number, boxes: Record<string, Array<{ left, right, top, bottom, width, height, text }>> }` over visible elements only (`getClientRects().length > 0`). Node side: `assertNoOverflow(measured)` (`scrollWidth <= viewport`), `assertInside(measured, selector)` (every box has `left >= 0` and `right <= viewport`), `assertMinSize(measured, selector, px)` (width and height).
  - `amberOutside(allowed: string[])` returns an expression whose value lists every visible element (as `{ tag, cls, text }`) whose computed `color`, `background-color`, `border-*-color` or `box-shadow` contains `rgb(242, 169, 0)` and which is not inside an element matching one of `allowed`. The allow-list used everywhere is `AMBER_ALLOWED = ['.top', '.a-wait', '.band .s-review', '.kh .s-review', '.lanes .s-review']`, exported beside it.

- [ ] **Step 1: Write the failing test** in `server/browser-dom.test.mjs` against `data:text/html,` pages (no server, fast):

```js
test('renderPage sets the width and returns what measure computes', { skip: !browser }, async () => {
  const { measured } = await renderPage(browser, 'data:text/html,<div id=m>m</div>', { until: 'id="m"', width: 390, measure: 'innerWidth' });
  assert.equal(measured, 390);
});
test('an action can wait and return a value', { skip: !browser }, async () => {
  const r = await renderPage(browser, PAGE, { until: 'id="m"', actions: ['new Promise((r) => setTimeout(() => r(7), 50))'] });
  assert.deepEqual(r.results, [7]);
});
test('renderWidths measures one page at each width in one browser', { skip: !browser }, async () => {
  const out = await renderWidths(browser, WIDE_PAGE, [390, 1500], { until: 'id="w"', measure: layoutProbe(['#w']) });
  assert.deepEqual(out.map((o) => o.measured.viewport), [390, 1500]);
  assert.throws(() => assertNoOverflow(out[0].measured));   // a 600px-wide box overflows 390
  assertNoOverflow(out[1].measured);
});
test('dragTo delivers a drop with the dragged data', { skip: !browser }, async () => {
  const r = await renderPage(browser, DRAG_PAGE, { until: 'id="b"', actions: [dragTo('#a', '#b')], measure: "document.getElementById('out').textContent" });
  assert.equal(r.measured, 'a-data');                        // #a's dragstart sets 'a-data'; #b's drop writes it to #out
});
test('colorScheme pins the media query and an object action flips it mid-page', { skip: !browser }, async () => {
  const r = await renderPage(browser, PAGE, { until: 'id="m"', colorScheme: 'dark', actions: ["matchMedia('(prefers-color-scheme: dark)').matches", { colorScheme: 'light' }, "matchMedia('(prefers-color-scheme: dark)').matches"] });
  assert.deepEqual(r.results, [true, null, false]);
});
test('amberOutside lists amber outside the allowed areas only', { skip: !browser }, async () => {
  const r = await renderPage(browser, AMBER_PAGE, { until: 'id="x"', measure: amberOutside(['.ok']) });   // amber in .ok and in #x
  assert.deepEqual(r.measured.map((e) => e.text), ['x']);
});
```

- [ ] **Step 2: Run it and see it fail**

Run `server/browser-dom.test.mjs`.
Expected: FAIL (`measured` undefined, `renderWidths` not exported).

- [ ] **Step 3: Implement** the options in `renderPage` (including `colorScheme` and object actions), the new `renderWidths`, `page-actions.mjs` and `layout-probe.mjs` (with `amberOutside` and `AMBER_ALLOWED`). Keep `VIEW_WIDTH`/`VIEW_HEIGHT` as the defaults. Update the file's header comment to list the new options and exports. Set `mobile: width <= 640` in `Emulation.setDeviceMetricsOverride`.

- [ ] **Step 4: Run it and see it pass**

Run `server/browser-dom.test.mjs`, then `server/waiting-board.test.mjs` and `server/questions-pages.test.mjs` (existing callers, unchanged).
Expected: `# fail 0` in all three.

- [ ] **Step 5: Commit** `server/browser-dom.mjs server/page-actions.mjs server/layout-probe.mjs server/browser-dom.test.mjs`.

### Task 2: Tab state, theme and project hue as pure modules

**Files:**
- Create: `ui/src/lib/tabState.mjs`, `tabState.d.ts`, `tabState.test.mjs`; `ui/src/lib/theme.mjs`, `theme.d.ts`, `theme.test.mjs`; `ui/src/lib/projectHue.mjs`, `projectHue.d.ts`, `projectHue.test.mjs`

**Interfaces:**
- Produces (`.d.ts` signatures):
  - `interface TabState { open: string[]; pinned: string[] }`
  - `initialTabs(pinned: string[]): TabState` returns open = the pinned keys (refresh: unpinned tabs are gone).
  - `withActive(state: TabState, activeKey: string | null): TabState` makes sure the route's project is open (a deep link opens its tab). It returns the same object when nothing changes.
  - `openTab(state, key): TabState`
  - `togglePin(state, key): TabState` (pinning and unpinning both leave the tab open)
  - `closeTab(state, key, activeKey: string | null): { state: TabState; goTo: string | null | undefined }`. It removes `key` from `open` only (a pinned tab returns after a refresh). `goTo` is `undefined` when the closed tab was not active, the neighbor's key in display order when it was (the next tab, else the previous one), and `null` (Home) when it was the last.
  - `orderedTabs(state): Array<{ key: string; pinned: boolean }>` lists pinned tabs first, then unpinned, each in open order (`proto-core.js` `tabs()`).
  - `type ThemeChoice = 'light' | 'dark' | 'system'`; `THEME_KEY = 'kit:theme'`; `parseThemeChoice(raw: unknown): ThemeChoice` (anything else gives `'system'`); `resolveTheme(choice: ThemeChoice, prefersDark: boolean): 'light' | 'dark'`.
  - `projectHue(key: string): number` folds each char code as `h = (h * 31 + code) % 360` (`proto-core.js` `hue`); `projectColor(key: string): string` returns `hsl(<hue> 62% 52%)`.

- [ ] **Step 1: Write the failing tests** (node:test, `assert/strict`):

```js
// tabState.test.mjs
test('refresh keeps only pinned tabs', () => assert.deepEqual(initialTabs(['A', 'B']), { open: ['A', 'B'], pinned: ['A', 'B'] }));
test('a deep link opens its project once', () => { const s = withActive(initialTabs(['A']), 'C'); assert.deepEqual(s.open, ['A', 'C']); assert.equal(withActive(s, 'C'), s); });
test('pinned tabs sort first', () => assert.deepEqual(orderedTabs({ open: ['C', 'A', 'B'], pinned: ['B'] }).map((t) => t.key), ['B', 'C', 'A']));
test('closing the active tab goes to its neighbor, the last one to Home', () => {
  assert.equal(closeTab({ open: ['A', 'B', 'C'], pinned: [] }, 'B', 'B').goTo, 'C');
  assert.equal(closeTab({ open: ['A', 'B'], pinned: [] }, 'B', 'B').goTo, 'A');
  assert.equal(closeTab({ open: ['A'], pinned: [] }, 'A', 'A').goTo, null);
  assert.equal(closeTab({ open: ['A', 'B'], pinned: [] }, 'A', 'B').goTo, undefined);
});
test('closing a pinned tab keeps the pin, so it returns after a refresh', () => {
  const { state } = closeTab({ open: ['A'], pinned: ['A'] }, 'A', null);
  assert.deepEqual(state, { open: [], pinned: ['A'] });
  assert.deepEqual(initialTabs(state.pinned).open, ['A']);
});
test('unpin then close removes it for good', () => { const s = togglePin({ open: ['A'], pinned: ['A'] }, 'A'); assert.deepEqual(initialTabs(closeTab(s, 'A', null).state.pinned).open, []); });
// theme.test.mjs
test('system follows the OS; explicit choices win', () => {
  assert.equal(resolveTheme('system', true), 'dark'); assert.equal(resolveTheme('system', false), 'light');
  assert.equal(resolveTheme('light', true), 'light'); assert.equal(resolveTheme('dark', false), 'dark');
});
test('an unknown stored value is System', () => { for (const v of [null, '', 'blue', 3]) assert.equal(parseThemeChoice(v), 'system'); });
// projectHue.test.mjs
test('a key always gets the same hue in 0..359', () => { assert.equal(projectHue('AB'), projectHue('AB')); assert.ok(projectHue('ZZZZ') < 360); assert.match(projectColor('AB'), /^hsl\(\d+ 62% 52%\)$/); });
```

- [ ] **Step 2: Run each and see it fail**

Run `ui/src/lib/tabState.test.mjs`, `ui/src/lib/theme.test.mjs`, `ui/src/lib/projectHue.test.mjs`.
Expected: FAIL (module not found).

- [ ] **Step 3: Implement** the three modules and their `.d.ts` files.

- [ ] **Step 4: Run the three files again.** Expected: `# fail 0` in each.

- [ ] **Step 5: Build.** The `.mjs` and `.d.ts` files are inside the UI source hash (`scripts/ui-sources.mjs`; test files are not). Expected: build passes.

- [ ] **Step 6: Commit** the nine files and `ui/dist/sources.sha`.

### Task 3: Tokens, fonts, theme and the app shell with the top bar

**Files:**
- Create: `ui/src/styles/tokens.css`, `ui/src/lib/useTheme.ts`, `ui/src/shell/AppShell.tsx`, `AppShell.css`, `TopBar.tsx`, `TopBar.css`, `UserMenu.tsx`, `ui/src/shell/useWaitingCount.ts`, `server/ui-fixture.mjs`
- Modify: `ui/src/main.tsx` (font imports, initial theme before render), `ui/src/index.css` (base styles on the new tokens), `ui/src/App.tsx` (wrap routes in `AppShell`; the old `NavBar` still renders inside it until Task 4), `ui/package.json` + `ui/package-lock.json` (fonts), `ui/src/components/nav/SecondaryNav.tsx` (drop `SettingsMenu`), `server/tabs.test.mjs` (use `ui-fixture.mjs` and `test-server.mjs`)
- Delete: `ui/src/components/nav/SettingsMenu.tsx` (its identity row moves into `UserMenu`)
- Test: `server/tabs.test.mjs`

**Interfaces:**
- Consumes: `parseThemeChoice`, `resolveTheme`, `THEME_KEY` (Task 2); `layoutProbe`, `assertNoOverflow`, `assertInside`, `renderWidths` (Task 1); `startServer` (`server/test-server.mjs`).
- Produces:
  - `useTheme(): { choice: ThemeChoice; setChoice(c: ThemeChoice): void }` writes `document.documentElement.dataset.theme` (`light` or `dark`), stores the choice under `THEME_KEY`, and listens to `matchMedia('(prefers-color-scheme: dark)')` `change` while the choice is `system`.
  - `<AppShell>` renders `div.app` (the container root: `container: app / inline-size`, full viewport height, flex column), `TopBar`, a slot for the tabs, and `main.body` (the one scrolling area) holding `<Outlet/>`.
  - `useWaitingCount(): number` is the count of `kind === 'review'` items over `getWaiting()`, reloaded on window `focus`.
  - `ui-fixture.mjs`: `writeUiStore(base: string, projects: FixtureProject[]): { projects: Record<string, string> }` (the registry object for `startServer`); `stampAgo(ms: number): string` returns `YYYY-MM-DD HH:MM` in UTC, the shape `scripts/md-body.mjs` `stamp()` writes. `FixtureProject = { folder, key, displayName?, uat?: 'required', broken?: boolean, tickets: Array<{ status, priority?, type?, title?, history?: string[], archived?: boolean, landed?: boolean }> }`. Ticket titles are invented ("alpha ticket 1").

- [ ] **Step 1: Move the fixture and write the failing tests.** Rewrite the head of `tabs.test.mjs` to build its store with `writeUiStore` (same four projects, same statuses, same pins, same question) and start with `startServer`. `UserMenu` reuses `Dropdown`, so the old dropdown test's `document.querySelector('.dropdown-trigger')` would hit the user chip. Retarget it to `.secondary-nav .dropdown-trigger` (Task 4 replaces that test). Then add:

```js
const THEME = 'document.documentElement.dataset.theme';
test('System is the default and follows the OS scheme live', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', colorScheme: 'light', actions: [THEME, { colorScheme: 'dark' }, THEME] });
  assert.deepEqual([r.results[0], r.results[2]], ['light', 'dark']);
});
test('a stored choice beats the OS and applies before first paint', { skip: !browser }, async () => {
  const dark = await page('/', { until: 'class="top"', colorScheme: 'light', beforeLoad: "localStorage.setItem('kit:theme','dark')", measure: 'getComputedStyle(document.body).backgroundColor' });
  assert.equal(dark.measured, 'rgb(8, 15, 22)');           // ground #080F16
  const light = await page('/', { until: 'class="top"', colorScheme: 'dark', beforeLoad: "localStorage.setItem('kit:theme','light')", measure: THEME });
  assert.equal(light.measured, 'light');
});
test('the user menu sets the theme and remembers it', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', actions: [click('.me'), clickText('[role="menu"] label', 'Dark'), "localStorage.getItem('kit:theme')", THEME] });
  assert.deepEqual(r.results.slice(-2), ['dark', 'dark']);
});
test('the top bar shows Waiting, Questions and Mentions with counts, and fits at 390 and 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/'), [390, 1500], { until: 'class="top"', measure: layoutProbe(['.top a', '.top .me']) });
  for (const v of views) { assertNoOverflow(v.measured); assertInside(v.measured, '.top a'); }
  assert.match(views[1].text, /Waiting\s*3/);              // 3 review tickets in the store
});
```

- [ ] **Step 2: Build, then Run `server/tabs.test.mjs`; see the new tests fail**

Expected: the four new tests FAIL; the moved fixture keeps the old tests green.

- [ ] **Step 3: Implement.**
  - `npm --prefix ui install @fontsource-variable/hanken-grotesk@^5.3.1 @fontsource-variable/jetbrains-mono@^5.3.1`; import both in `main.tsx`. `--font: 'Hanken Grotesk Variable', system-ui, 'Segoe UI', sans-serif`; `--mono: 'JetBrains Mono Variable', ui-monospace, Consolas, monospace`.
  - `tokens.css`: the Global Constraints values as `html{}` / `html[data-theme=dark]{}` custom properties, named as in `kit.css` lines 3-14 (`--ground --panel --panel2 --ink --dim --line --bar --barink --bardim --lamp --lampink --doing --done --todo --crit --hover`). Until Task 16, alias the old names so the old pages follow the theme: `--surface: var(--panel); --surface-2: var(--ground); --border: var(--line); --text: var(--ink); --text-dim: var(--dim); --accent: var(--doing)`. Remove the old `prefers-color-scheme` block from `index.css`.
  - `main.tsx` sets `data-theme` from storage and `matchMedia` before `createRoot(...).render`, so there is no flash.
  - `TopBar`: `kit.css` `.top`, `.brand`, `.att`, `.badge`, `.badge.quiet`, `.me`. Waiting links to `/`, Questions to `/questions`, Mentions to `/mentions`. Badges: Waiting = `useWaitingCount()` (amber, hidden at 0); Questions = unseen answers (amber) when above 0, else the open count (`.badge.quiet`); Mentions = `useUnreadMentions()` (amber, hidden at 0). At ≤640 the labels hide (`kit.css` lines 129-133).
  - `UserMenu` (reuses `components/nav/Dropdown.tsx`): the chip shows the alias initial (`useIdentity`). The menu has a "Signed in as" row and a Theme radio group (Light, Dark, System) bound to `useTheme`.

- [ ] **Step 4: Build, then Run `server/tabs.test.mjs`.** Expected: `# fail 0`.

- [ ] **Step 5: Commit** the source files, `ui/package.json`, `ui/package-lock.json`, `server/ui-fixture.mjs`, `server/tabs.test.mjs`, `ui/dist`.

### Task 4: Project tab bar, `+ Project` list and the phone switcher

**Files:**
- Create: `ui/src/shell/tabs/TabsProvider.tsx`, `ProjectTabBar.tsx`, `ProjectTabBar.css`, `ProjectPicker.tsx`, `ProjectPicker.css`, `PhoneSwitcher.tsx`, `PhoneSwitcher.css`, `useKeepTabInView.ts`; `ui/src/shell/useProjectCounts.ts`
- Modify: `ui/src/shell/AppShell.tsx` (render the tab bar and the switcher; drop `NavBar`), `ui/src/types/index.ts` (`MentionsResponse.projects: MentionProject[]`, `MentionProject = { key; name; total; unread }`, as `server/services/mentions.mjs:39` returns), `server/tabs.test.mjs`, `server/ui-fixture.mjs` (two more projects with long invented names)
- Delete: `ui/src/components/nav/{NavBar,TabBar,SecondaryNav,ProjectSelector,MentionsTab,QuestionsTab}.tsx`, `useTabs.ts`, `NavBar.css`, `TabBar.css` (keep `Dropdown.tsx`, `pinnedStore.ts`, `useUnreadMentions.ts`)
- Test: `server/tabs.test.mjs`

**Interfaces:**
- Consumes: `tabState.mjs` (Task 2), `projectColor` (Task 2), `loadPinned`/`savePinned` (`components/nav/pinnedStore.ts`, unchanged), `projectKeyFromPath` (moves from the deleted `useTabs.ts` into `TabsProvider.tsx`, same signature).
- Produces:
  - `useTabs(): { tabs: Array<{ key; label; reviewCount; pinned; active }>; activeKey: string | null; open(key: string): void; close(key: string): void; togglePin(key: string): void; projects: ProjectSummary[]; loaded: boolean }`. `close` navigates per `closeTab().goTo` (`undefined` stays, `null` goes to `/`). `label` is `displayName`, else `'…'` while loading, else `'Project not found'` (today's `useTabs` labels). Projects reload on `PROJECTS_CHANGED_EVENT`.
  - `useProjectCounts(): { questionsOpen(folder: string): number; mentionsUnread(key: string): number }`. It uses one `getQuestions({ pageSize: 10 })` (its `projects[]` carries every project's open count) and one `getMentions()` (its `projects[]` carries every project's unread count). It reloads on `MENTIONS_CHANGED_EVENT`, window `focus`, and when `useQuestionCounts()` changes. This replaces "fetch once per open project" with two requests in all; the counts are the same.

- [ ] **Step 1: Write the failing tests** (replace the old dropdown test and rewrite the pins test against the new markup):

```js
test('+ Project lists every project by its proper name, the broken one too', { skip: !browser }, async () => {
  const { text } = await page('/', { until: 'class="padd', actions: [click('.padd')] });
  for (const { name } of PROJECTS) assert.match(text, new RegExp(name));
  noCodes(text, 'the project list');
});
test('pins: pinned tabs come back by name, a gone project says so, no pin shows no tab', { skip: !browser }, async () => {
  const pinned = await page('/', { until: 'class="pbar', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs', '${PINS}')` });
  assert.deepEqual([...pinned.html.matchAll(/<span class="nm">([^<]*)</g)].map((m) => m[1]), ['Alpha Yard', 'Project not found']);
  const none = await page('/', { until: 'class="pbar', beforeLoad: "localStorage.removeItem('kit:pinned-project-tabs')" });
  assert.doesNotMatch(none.html, /class="ptab/);
});
test('close: the active tab hands over to its neighbor; the last one goes Home; a pinned one returns after refresh', { skip: !browser }, async () => {
  const NONE = "localStorage.removeItem('kit:pinned-project-tabs')";
  const r = await page('/p/AYD', { until: 'ptab active', beforeLoad: NONE, actions: [click('.padd'), clickText('.picker .it', 'Beta Works'), click('.ptab.active .cx'), 'location.pathname', click('.ptab.active .cx'), 'location.pathname'] });
  assert.deepEqual([r.results[3], r.results[5]], ['/p/AYD', '/']);
  const back = await page('/p/AYD', { until: 'ptab active', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs','["AYD"]')`, actions: [click('.ptab.active .cx')] });
  assert.doesNotMatch(back.html, /class="ptab/);              // closed now
  const refreshed = await page('/', { until: 'class="pbar', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs','["AYD"]')` });
  assert.match(refreshed.html, /<span class="nm">Alpha Yard</);  // a pinned tab returns
});
test('the active tab stays clear of + Project at 760 wide with six tabs open', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/LONGB'), [760], { until: 'ptab active', beforeLoad: SIX_PINS, measure: layoutProbe(['.ptab.active', '.padd']) });
  assert.ok(v.measured.boxes['.ptab.active'][0].right <= v.measured.boxes['.padd'][0].left);
  assertInside(v.measured, '.padd');
});
test('closing the last tab at 760 leaves no blank run at the end of the bar', { skip: !browser }, async () => {
  const BAR = "(() => { const b = document.querySelector('.pbar'); return { left: b.scrollLeft, max: b.scrollWidth - b.clientWidth }; })()";
  const r = await page('/p/LONGB', { width: 760, until: 'ptab active', beforeLoad: SIX_PINS, actions: [click('.ptab:last-of-type .cx'), BAR] });
  const { left, max } = r.results.at(-1); assert.ok(left <= max);
});
test('phone: one switcher button, a sheet with 44px pin and close, nothing wider than the screen', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/AYD'), [390], { until: 'class="pswitch', actions: [click('.pswitch .cur')], measure: layoutProbe(['.pbar', '.pswitch .cur', '.srow .px', '.srow .cx']) });
  assert.equal(v.measured.boxes['.pbar'].length, 0);
  assertMinSize(v.measured, '.srow .px', 44); assertMinSize(v.measured, '.srow .cx', 44);
  assertNoOverflow(v.measured); assert.match(v.text, /Alpha Yard/); noCodes(v.text, 'the switcher');
});
```

- [ ] **Step 2: Build, then Run `server/tabs.test.mjs`; see them fail.** Expected: the six tests FAIL.

- [ ] **Step 3: Implement.**
  - `ProjectTabBar`: `kit.css` `.pbar`, `.ptab` (with `--h: projectColor(key)`), `.ptab .dot`, `.nm`, `.badge` (quiet unless active, `kit.css:58-59`), `.px`/`.cx` (pin/close; 34px under `pointer:coarse`, `kit.css:70`), `.ptab.loose .nm` italic for unpinned, `.ptab.active` (inset hue edge), `.padd` sticky right (`kit.css:67-69`). `useKeepTabInView` restores `scrollLeft` across renders and scrolls the active tab clear of `.padd` with a 12px margin (`proto-core.js` `keepTabInView`). It runs in a layout effect, not a timer.
  - `ProjectPicker`: opens under `+ Project`, clamped inside the screen with a 12px edge (`kit.css` `.pickwrap`, `.picker`; `proto-core.js` `render()` clamp). It has a find box over the display name and folder name and the hint "Opens as a tab. Pin it to bring it back after a refresh." Rows (`.picker .it`) show a dot, name, pin mark, "N open" and the review count in `.badge` styled quiet (`kit.css:83`), sorted by review count, highest first. Choosing a row navigates to `/p/:key`, which opens the tab through `withActive`. Outside click and Escape close it.
  - `PhoneSwitcher` (≤640, CSS only: both bar and switcher render; `kit.css:84-103` hides one): `.pswitch .cur` shows a dot, the current project name (or "Choose a project" off a project route), "N open" and a chevron. The `.sheet` has "Open projects" `.srow` rows (52px min height, 44px `.px`/`.cx`, italic name when unpinned), then "Add a project" with `.pfind` and the projects not open. Pin and close keep the sheet open; choosing a project closes it.
  - Find-box matching may use the folder name; the key is never shown.

- [ ] **Step 4: Build, then Run `server/tabs.test.mjs`.** Expected: `# fail 0`.

- [ ] **Step 5: Commit** the created and deleted files, `ui/src/types/index.ts`, `server/tabs.test.mjs`, `server/ui-fixture.mjs`, `ui/dist`.

### Task 5: Project head, page-tab sub-routes, toast host

**Files:**
- Create: `ui/src/shell/ProjectShell.tsx`, `ProjectHead.tsx`, `ProjectHead.css`, `useProject.ts`, `Toast.tsx`, `Toast.css`
- Modify: `ui/src/App.tsx` (route table), `ui/src/pages/ProjectSettings.tsx:29` (fallback `project.displayName ?? project.name`, never the key), `server/tabs.test.mjs`
- Test: `server/tabs.test.mjs`

**Interfaces:**
- Consumes: `useTabs` (Task 4), `useProjectCounts` (Task 4), `projectColor` (Task 2).
- Produces:
  - `useProject(): { key: string; project: ProjectSummary | null; loaded: boolean }` reads the `Outlet` context of `ProjectShell`. Every project screen uses it.
  - `useToast(): { show(text: string, opts?: { ms?: number }): void }`. One toast at a time; with no `ms` it stays until dismissed (the X) or replaced. Markup and style follow `panels.css` `.toast`, with no Undo button.
  - Route table (interim screens noted; each later task swaps one element):

| Path | Element in landing 1 | Replaced in |
|---|---|---|
| `/` | old `WaitingBoard` | Task 14 |
| `/all` | old `AllBoards` | Task 16 restyle |
| `/questions`, `/mentions` | old pages | Tasks 11, 12 |
| `/p/:key` (index, Overview) | old `ProjectBoard` | Task 7 |
| `/p/:key/kanban` | old `ProjectBoard` | Task 10 |
| `/p/:key/questions`, `/p/:key/mentions` | old cross-project pages | Tasks 11, 12 |
| `/p/:key/settings` | old `ProjectSettings` | Task 13 |
| `/p/:key/t/:id` | `TicketDetail`; no page tab marked active | Task 15 restyle |

- [ ] **Step 1: Write the failing tests:**

```js
test('the project head shows the name, five page tabs with counts, New ticket, and no project code', { skip: !browser }, async () => {
  const { text, html } = await page('/p/AYD', { until: 'class="phead' });
  assert.match(text, /Alpha Yard/);
  for (const t of ['Overview', 'Kanban', 'Questions', 'Mentions', 'Settings']) assert.match(text, new RegExp(t));
  assert.match(text, /Kanban\s*6/);                       // openCount
  assert.doesNotMatch(html, /class="key"/);                // KIT-D186: no key chip
  noCodes(text, 'the project head');
});
test('every page tab is inside the screen at 390; nothing overflows at 390 or 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/p/AYD'), [390, 1500], { until: 'class="phead', measure: layoutProbe(['.ptabs a', '.phead .acts .btn']) });
  for (const v of views) { assertNoOverflow(v.measured); assertInside(v.measured, '.ptabs a'); assertInside(v.measured, '.phead .acts .btn'); }
});
test('a gone project says so in tab and head', { skip: !browser }, async () => {
  const { text } = await page('/p/GONE', { until: 'Project not found' });
  assert.match(text, /Project not found/); noCodes(text, 'a gone project');
});
test('page tabs are addresses: /p/AYD/kanban marks Kanban; /p/AYD/settings still opens settings', { skip: !browser }, async () => {
  const CURRENT = "document.querySelector('.ptabs a[aria-current=\"page\"]').textContent";
  assert.match((await page('/p/AYD/kanban', { until: 'class="phead', measure: CURRENT })).measured, /^Kanban/);
  const s = await page('/p/AYD/settings', { until: 'Display title', measure: CURRENT });
  assert.match(s.measured, /^Settings/); assert.match(s.text, /Display title/);
});
```

Keep the old board, settings and ticket tests (`'Alpha Yard board'`, `'7 tickets'`, `'Alpha Yard settings'`, `'alpha ticket 1'`): the interim routes still render those pages.

- [ ] **Step 2: Build, then Run `server/tabs.test.mjs`; see the four new tests fail.**

- [ ] **Step 3: Implement.**
  - `ProjectHead`: `kit.css` `.phead`, `.phead h1`, `.ptabs`, `.ptabs a.on` (hue underline), `.acts`, `.btn` (the New ticket button opens the existing `Modal` + `NewTicketForm`, as `ProjectBoard.tsx:62-72` does; icon only at ≤640, `kit.css:132`). At ≥900 the tabs sit on the title row (`kit.css:123-128`).
  - **KIT-D186 gap:** the spec's head shows a "key chip" (`kit.css` `.phead h1 .key`). That chip is a project code outside a ticket id, so it is left out. The open question goes to Chris (see the end of this plan).
  - **Override `kit.css` `.ptabs`** (horizontal scroll) at ≤640: the five tabs share the row (`flex: 1 1 0; min-width: 0`), with the label and count stacked like `panels.css` `.lanes button` (lines 93-96). No `overflow-x`.
  - Page-tab badges are all quiet (`.badge.dim`): Kanban = `openCount`, Questions = `questionsOpen(project.name)`, Mentions = `mentionsUnread(key)`. Hidden at 0, except Kanban, which always shows. The mockup's amber head badges break the amber rule. Until Task 11 the Questions page tab links to `/p/:key/questions?project=<folder>`.
  - `ProjectShell` sets `--h: projectColor(key)` on the head. For an unknown key it renders the head with "Project not found" and an error state body.

- [ ] **Step 4: Build, then Run `server/tabs.test.mjs`, `server/waiting-board.test.mjs`, `server/questions-pages.test.mjs`, `server/questions.test.mjs`** (landing 1 rewraps every page), **then Check the build.** Expected: `# fail 0` in each.

- [ ] **Step 5: Commit** the source, `server/tabs.test.mjs`, `ui/dist`. **Landing 1 is done:** Chris can try the new top bar, tabs, pins, switcher, theme and head. The pages inside are the old ones. Until Task 11 the project Questions tab hosts the old page. Its link carries `?project=<folder>`, which the old page already reads, so it opens filtered to the project; Task 11 drops the query. Until Task 12 the Mentions tab shows every project's mentions.

---

## Landing 2: Overview

### Task 6: Overview panel logic and the card sort

**Files:**
- Create: `ui/src/lib/lanes.mjs`, `lanes.d.ts`, `lanes.test.mjs` (the sort and lane names only; Task 9 adds the move rules), `ui/src/lib/overview.mjs`, `overview.d.ts`, `overview.test.mjs`
- Modify: `ui/src/lib/status.ts` (re-export `STATUS_LABELS` from `lanes`, so the board and ticket detail share one set of words)

**Interfaces:**
- Produces:
  - `LANES: ReadonlyArray<{ status: 'todo' | 'doing' | 'review' | 'done'; label: string }>` = To do / In progress / Waiting on you / Done (spec §4). `STATUS_LABELS: Record<string, string>` built from it.
  - `sortCards<T extends { id: string; priority: string }>(tickets: T[], priorities: string[]): T[]` sorts by the index in `priorities` (the project's configured order, highest first; an unknown priority sorts last), then by id with the numeric suffix compared as a number (the same rule as `scripts/id-utils.mjs` `compareIds`: `KIT-T999` before `KIT-T1000`).
  - `summarize(tickets: { status: string }[]): { open: number; review: number; doing: number; todo: number }`
  - `overviewPanels({ tickets, priorities, questions, mentions }): { waiting; questions; mentions; doing; next }`. `waiting`/`doing`/`next` are the `review`/`doing`/`todo` tickets through `sortCards`. `questions` keeps records with `status === 'open' || unseen`, in server order. `mentions` keeps `unread` ones, in server order.
  - `leadMarker(priority: string): 'critical' | 'high' | null`
  - `NARROW_ROWS = { lead: 8, other: 4 }`

- [ ] **Step 1: Write the failing tests:**

```js
test('cards sort by the project priority order, then id numerically', () => {
  const out = sortCards([{ id: 'A-T10', priority: 'low' }, { id: 'A-T9', priority: 'critical' }, { id: 'A-T1000', priority: 'high' }, { id: 'A-T999', priority: 'high' }, { id: 'A-T2', priority: 'odd' }], ['critical', 'high', 'medium', 'low']);
  assert.deepEqual(out.map((t) => t.id), ['A-T9', 'A-T999', 'A-T1000', 'A-T10', 'A-T2']);
});
test('lane words are the spec words', () => assert.deepEqual(LANES.map((l) => l.label), ['To do', 'In progress', 'Waiting on you', 'Done']));
test('summary counts open as todo+doing+review; done is not open', () => assert.deepEqual(summarize([{ status: 'todo' }, { status: 'review' }, { status: 'done' }]), { open: 2, review: 1, doing: 0, todo: 1 }));
test('questions panel keeps open or unseen; mentions panel keeps unread', () => {
  const p = overviewPanels({ tickets: [], priorities: [], questions: [{ status: 'open', unseen: false }, { status: 'answered', unseen: true }, { status: 'answered', unseen: false }], mentions: [{ unread: true }, { unread: false }] });
  assert.equal(p.questions.length, 2); assert.equal(p.mentions.length, 1);
});
test('only critical and high get a lead marker', () => assert.deepEqual(['critical', 'high', 'medium', 'low'].map(leadMarker), ['critical', 'high', null, null]));
```

- [ ] **Step 2: Run `ui/src/lib/lanes.test.mjs` and `ui/src/lib/overview.test.mjs`; see them fail** (module not found).
- [ ] **Step 3: Implement** the modules and `.d.ts` files; change `status.ts` to import the labels. Ticket detail now reads "In progress" and "Waiting on you" (one set of words; see the questions).
- [ ] **Step 4: Run both files again.** Expected: `# fail 0` in each.
- [ ] **Step 5: Build.** Expected: build passes.
- [ ] **Step 6: Commit** the six new files, `status.ts`, `ui/dist`.

### Task 7: Overview screen

**Files:**
- Create: `ui/src/screens/overview/OverviewScreen.tsx`, `SummaryLine.tsx`, `OverviewPanel.tsx`, `TicketRow.tsx`, `QuestionRow.tsx`, `MentionRow.tsx`, `useOverviewData.ts`, `Overview.css`
- Modify: `ui/src/App.tsx` (`/p/:key` index renders `OverviewScreen`), `ui/src/services/api.ts` (`getMentions(opts?: { agent?: string; project?: string })`; update the existing callers `useUnreadMentions.ts`, `useProjectCounts.ts`, `pages/Mentions.tsx`), `server/tabs.test.mjs` (the old "a project board holds every ticket" test moves to `/p/AYD/kanban`, still the old board)
- Test: `server/ui-overview.test.mjs` (create)

**Interfaces:**
- Consumes: `overviewPanels`, `summarize`, `leadMarker`, `NARROW_ROWS` (Task 6); `useProject` (Task 5); `getTickets(key)`, `getQuestions({ project: project.name, pageSize: 100 })`, `getMentions({ project: key })`; `relativeTime` (`ui/src/lib/time.ts`) for ages.
- Produces: `useOverviewData(key, folder): { tickets, questions, mentions, loading, error, reload }`. It reloads on mount, window `focus` and `PROJECTS_CHANGED_EVENT`.

- [ ] **Step 1: Write the failing test file** with its own `writeUiStore` fixture: project OVR with 10 review tickets (mixed priorities, one critical), 6 doing, 5 todo, 1 open question, 2 unread mentions (posted after start through `POST /api/projects/OVR/tickets/OVR-T001/comments` with `{ text: '@user look', author: 'agent-a' }`); project EMP with no tickets.

```js
test('1500 wide: three columns, Waiting on you spans both rows, tiles fill the window height', async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [1500], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel', '.ov .a-wait', '.body']) });
  const xs = new Set(v.measured.boxes['.ov .panel'].map((b) => Math.round(b.left))); assert.equal(xs.size, 3);
  const others = v.measured.boxes['.ov .panel'].filter((b) => b.left > v.measured.boxes['.ov .a-wait'][0].right);
  assert.ok(Math.abs(v.measured.boxes['.ov .a-wait'][0].height - (others[0].height * 2 + 12)) <= 2);   // gap 12
  assert.ok(v.measured.boxes['.body'][0].bottom >= v.measured.viewportHeight - 1 && v.measured.scrollWidth <= v.measured.viewport);
});
test('1000 wide: two columns (1.5fr, 1fr), Waiting on you spans two of three rows', async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [1000], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel', '.ov .a-wait', '.ov .a-ques']) });
  assert.equal(new Set(v.measured.boxes['.ov .panel'].map((b) => Math.round(b.left))).size, 2);
  const lead = v.measured.boxes['.ov .a-wait'][0]; const side = v.measured.boxes['.ov .a-ques'][0];
  assert.ok(Math.abs(lead.width / side.width - 1.5) <= 0.05);
  assert.ok(Math.abs(lead.height - (side.height * 2 + 12)) <= 2);
});
test('390 wide: one column in order Waiting, Questions, Mentions, In progress, Up next; 8 lead rows, 4 others; See all links', async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [390], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel h2', '.ov .a-wait .row', '.ov .a-doing .row']) });
  assert.deepEqual(v.measured.boxes['.ov .panel h2'].sort((a, b) => a.top - b.top).map((b) => b.text), ['Waiting on you', 'Questions', 'Mentions', 'In progress', 'Up next']);
  assert.equal(v.measured.boxes['.ov .a-wait .row'].length, 8); assert.equal(v.measured.boxes['.ov .a-doing .row'].length, 4);
  assert.match(v.text, /See all 10 in Kanban/); assert.match(v.text, /See all 6 in Kanban/); assertNoOverflow(v.measured);
});
test('amber appears only where the spec allows it', async () => {
  for (const width of [390, 1500]) assert.deepEqual((await page('/p/OVR', { width, until: 'Waiting on you', measure: amberOutside(AMBER_ALLOWED) })).measured, []);
});
test('the summary line: 21 open, 6 in progress · 5 to do, one colored segment', async () => {
  const AMBER_SEGMENTS = "[...document.querySelectorAll('.band .pipe i')].filter((i) => getComputedStyle(i).backgroundColor === 'rgb(242, 169, 0)').length";
  const { text, measured } = await page('/p/OVR', { until: 'Waiting on you', measure: AMBER_SEGMENTS });
  assert.match(text, /21\s*open/); assert.match(text, /6 in progress · 5 to do/); assert.equal(measured, 1);
});
test("an empty project's Overview: 0 open, every panel says Nothing here", async () => {
  const { text } = await page('/p/EMP', { until: 'Waiting on you' });
  assert.match(text, /0\s*open/); assert.equal(text.match(/Nothing here/g).length, 5); assert.doesNotMatch(text, /NaN/);
});
test('Overview shows the project name, never its code', async () => noCodes((await page('/p/OVR', { until: 'Waiting on you' })).text, 'the Overview'));
```

- [ ] **Step 2: Build, then Run `server/ui-overview.test.mjs`; see it fail** (the route still renders the old board).
- [ ] **Step 3: Implement** to `panels.css` lines 21-69 (`.band`; `.pipe` with doing/todo segments in `--line` and only review in `--lamp`; `.cols` grid areas and the 900/1250 rules; `.ov .a-wait` raised; other panels outlined; `.ov .row` one line; `.tid` mono; `.mk.new` ink dot; `.rest` "See all N in Kanban/questions/mentions"). Copy and sizes come from spec §3: lead title 18px, amber count pill, ink 14.5px titles; quiet titles 13.5px dim.
  - **Overrides:** `panels.css` `.row .ud` (amber unread dot) is not used; the Overview marks new rows with `.mk.new` (ink). `kit.css:140` `.pri.high` (amber) is replaced by `--dim`, and critical is `--crit`, in the lead panel only.
  - "See all" links go to `/p/:key/kanban?lane=review|doing|todo`, `/p/:key/questions` and `/p/:key/mentions`. They show at <900 only when the list is longer than its row cap.
  - Rows: a ticket goes to `/p/:key/t/:id`, a question to `/p/:key/questions?sel=<id>`, a mention to `/p/:key/t/:id#comment-<ordinal>`.
  - Empty panels say "Nothing here". Mentions show `@author`. Question and mention rows show an age (`relativeTime`); ticket rows show none.
- [ ] **Step 4: Build, then Run `server/ui-overview.test.mjs` and `server/tabs.test.mjs`, then Check the build.** Expected: `# fail 0` in each.
- [ ] **Step 5: Commit** the source, both tests, `ui/dist`. **Landing 2 is done:** Chris can open any project and see its Overview at any width.

---

## Landing 3: Kanban with moves, and the Done lane's server change

### Task 8: The ticket list returns tickets closed in the last N hours, with `closedAt`

Load the `db-discipline` skill before writing the SQL.

**Files:**
- Create: `server/services/closed-window.mjs`, `server/closed-tickets.test.mjs`
- Modify: `server/services/cache-read.mjs` (add `fetchClosedTickets`), `server/services/projects.mjs:56-61` (`listTickets`), `server/routes/projects.mjs:25-28`

**Interfaces:**
- Produces:
  - `parseWindowHours(raw: unknown): number | null`. Absent or empty gives `null`; a whole number 1 to 168 gives the number; anything else throws `ApiError(400, 'closedWithinHours must be a whole number of hours from 1 to 168', 'bad_request')`.
  - `windowStart(now: Date, hours: number): string` returns `YYYY-MM-DDTHH:MM` in UTC (the `history.ts` shape `scripts/db-parse.mjs:83` stores; `scripts/md-body.mjs` `stamp()` writes UTC).
  - `closedAtIso(ts: string): string` returns `${ts}:00Z` for `YYYY-MM-DDTHH:MM`, or `${ts}T00:00:00Z` for a date-only stamp.
  - `fetchClosedTickets(handle, key: string, since: string): Array<{ id, type, status, priority, title, milestone, fts_rowid, closed_at }>` returns tickets in scope with `status = 'done'` (archived or not) whose latest `history` row with `event = 'status'` and `detail LIKE '%→ done%'` has `ts >= since`. One query with bound params and explicit columns: `JOIN history`, `GROUP BY items.id`, `HAVING MAX(ts) >= ?`.
  - `listTickets(config, project, status, closedWithinHours: number | null = null)`. With `null`, the output is today's, unchanged. With a window it returns the non-`done` rows of `fetchTickets` plus `fetchClosedTickets`, each closed row carrying `closedAt: closedAtIso(closed_at)`, still sorted by id. The `status` filter, when given, applies to the merged list.
  - Route `GET /api/projects/:key/tickets?closedWithinHours=24`; meta adds `closedWithinHours`.
  - The window is computed at read time from the cache the server already keeps fresh. There is no timer (KIT-D187).

- [ ] **Step 1: Write the failing test** `server/closed-tickets.test.mjs` with the in-process setup of `server/server.test.mjs:16-139` (temp `CLAUDE_PLUGIN_ROOT`, throwaway registry, `createStaticDiscovery`, `buildApp`). Fixture project CLS:
  - T001 todo.
  - T002 archived done, closed 1 h ago.
  - T003 archived done, closed 30 h ago.
  - T004 done in `tickets/`, with no close event.
  - T005 doing: closed 2 h ago, then reopened 1 h ago.
  - T006 archived done: closed 50 h ago and again 3 h ago.
  - T007 archived done, closed at the fixed stamp `2026-01-02 12:30`.
  - T008 archived done, closed at the fixed stamp `2026-01-02 12:29`.

  Closes are History lines `- [<stamp>] (status) review → done`, with relative stamps from `stampAgo` except T007 and T008. Those two are old for the route tests and serve the edge test, which calls `fetchClosedTickets` directly with an explicit `since`, so no clock is involved.

```js
test('without the window the list is unchanged', async () => assert.deepEqual(ids(await get('/api/projects/CLS/tickets')), ['CLS-T001', 'CLS-T004', 'CLS-T005']));
test('closedWithinHours=24 adds what closed in the last 24 hours, with closedAt in UTC', async () => {
  const r = await get('/api/projects/CLS/tickets?closedWithinHours=24');
  assert.deepEqual(ids(r), ['CLS-T001', 'CLS-T002', 'CLS-T005', 'CLS-T006']);
  assert.match(r.body.data.find((t) => t.id === 'CLS-T002').closedAt, /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
});
test('a reopened ticket sits in its lane, not Done', async () => {
  const t5 = (await get('/api/projects/CLS/tickets?closedWithinHours=24')).body.data.find((t) => t.id === 'CLS-T005');
  assert.equal(t5.status, 'doing'); assert.equal(t5.closedAt, undefined);
});
test('a done ticket with no close event is left out', async () => assert.ok(!ids(await get('/api/projects/CLS/tickets?closedWithinHours=24')).includes('CLS-T004')));
test('the latest close counts', async () => {
  const t6 = (await get('/api/projects/CLS/tickets?closedWithinHours=24')).body.data.find((t) => t.id === 'CLS-T006');
  assert.ok(Math.abs(Date.parse(t6.closedAt) - (Date.now() - 3 * 3600e3)) < 2 * 60e3);
});
test('the window edge is inclusive to the minute', async () => {
  const rows = await withCache(config, (h) => fetchClosedTickets(h, 'CLS', '2026-01-02T12:30'));
  assert.ok(rows.some((r) => r.id === 'CLS-T007')); assert.ok(!rows.some((r) => r.id === 'CLS-T008'));
});
test('a bad window is a 400', async () => { for (const v of ['0', '169', '1.5', 'x']) assert.equal((await get(`/api/projects/CLS/tickets?closedWithinHours=${v}`)).status, 400); });
test('windowStart and closedAtIso', () => { assert.equal(windowStart(new Date('2026-12-09T12:30:45Z'), 24), '2026-12-08T12:30'); assert.equal(closedAtIso('2026-12-08'), '2026-12-08T00:00:00Z'); });
```

- [ ] **Step 2: Run `server/closed-tickets.test.mjs`; see it fail** (the window tests fail; the unchanged-list test passes).
- [ ] **Step 3: Implement** the four changes.
- [ ] **Step 4: Run `server/closed-tickets.test.mjs`, then `server/server.test.mjs`** (the route file it covers changed; it is one file, not the suite). Expected: `# fail 0` in both.
- [ ] **Step 5: A refused move leaves no comment.** In `server/services/writes.mjs` `setTicketStatus` (lines 252-259 write the send-back comment and its @mention before the move), check the landed-commits rule of `scripts/landed.mjs:50-56` (a move to `todo` of a ticket with recorded landed commits and no `remaining`) first, and write nothing when it will refuse. Test in the new `server/move-refusal.test.mjs`: a backward move to `todo` of a ticket with landed commits answers 400 and the ticket file's Notes and History are byte-identical before and after. Run that file and `server/server.test.mjs`; expected `# fail 0`.
- [ ] **Step 6: Commit** the five server files, `server/services/writes.mjs` and `server/move-refusal.test.mjs`.

### Task 9: Move rules and the Done window constant

**Files:**
- Modify: `ui/src/lib/lanes.mjs`, `lanes.d.ts`, `lanes.test.mjs`

**Interfaces:**
- Produces:
  - `type MoveOutcome = 'none' | 'refused-done' | 'needs-reason' | 'direct'`; `planMove(from: string, to: string): MoveOutcome`. Same lane or an unknown status gives `'none'`. `from` or `to` equal to `done` gives `'refused-done'`. `to` earlier in `LANES` order gives `'needs-reason'`. Otherwise `'direct'`.
  - `moveTargets(from: string): Lane[]` lists the lanes the Move menu offers: To do, In progress and Waiting on you, minus `from`; empty for `done`. (The mockup's `proto-drag.js` `moveMenu` offers Done; the spec does not.)
  - `sortDone<T extends { id: string; closedAt?: string }>(tickets: T[]): T[]` puts the newest `closedAt` first.
  - `matchesFind(ticket: { id: string; title: string }, needle: string): boolean` is a case-insensitive substring test on the id or title.
  - `TYPE_FILTERS = ['all', 'bug', 'feature', 'tech-debt']` (spec §4 verbatim; label "All" for `all`); `DONE_WINDOW_HOURS = 24`; `MOVE_TOAST_MS = 4000`; `DONE_EMPTY = 'Nothing closed in the last day'`.

- [ ] **Step 1: Write the failing tests:**

```js
test('forward moves go straight; backward ones need a reason; Done takes and gives nothing', () => {
  assert.equal(planMove('todo', 'doing'), 'direct'); assert.equal(planMove('doing', 'review'), 'direct');
  assert.equal(planMove('review', 'doing'), 'needs-reason'); assert.equal(planMove('doing', 'todo'), 'needs-reason');
  assert.equal(planMove('review', 'done'), 'refused-done'); assert.equal(planMove('done', 'doing'), 'refused-done');
  assert.equal(planMove('doing', 'doing'), 'none'); assert.equal(planMove('superseded', 'doing'), 'none');
});
test('the Move menu never offers Done', () => { assert.deepEqual(moveTargets('review').map((l) => l.status), ['todo', 'doing']); assert.deepEqual(moveTargets('done'), []); });
test('Done sorts newest close first', () => assert.deepEqual(sortDone([{ id: 'A-T1', closedAt: '2026-12-09T01:00:00Z' }, { id: 'A-T2', closedAt: '2026-12-09T05:00:00Z' }]).map((t) => t.id), ['A-T2', 'A-T1']));
test('the window is 24 hours and the toast 4 seconds', () => { assert.equal(DONE_WINDOW_HOURS, 24); assert.equal(MOVE_TOAST_MS, 4000); });
```

- [ ] **Step 2: Run `ui/src/lib/lanes.test.mjs`; see the new tests fail** (`planMove` not exported).
- [ ] **Step 3: Implement** the additions in `lanes.mjs` and `lanes.d.ts`.
- [ ] **Step 4: Run `ui/src/lib/lanes.test.mjs`.** Expected: `# fail 0`.
- [ ] **Step 5: Build.** Expected: build passes.
- [ ] **Step 6: Commit** the three files and `ui/dist/sources.sha`.

### Task 10: Kanban screen with drag, Move menu, reason dialog and snap-back

**Files:**
- Create: `ui/src/screens/kanban/KanbanScreen.tsx`, `KanbanToolbar.tsx`, `LaneButtons.tsx`, `KanbanColumn.tsx`, `KanbanCard.tsx`, `MoveMenu.tsx`, `ReasonDialog.tsx`, `useBoardMoves.ts`, `useLaneDrop.ts`, `useBoardTickets.ts`, `Kanban.css`
- Modify: `ui/src/App.tsx` (`/p/:key/kanban` renders `KanbanScreen`), `ui/src/services/api.ts` (`getTickets(key: string, opts?: { status?: string; closedWithinHours?: number })`; update `components/ProjectSection.tsx` and `screens/overview/useOverviewData.ts`), `ui/src/types/index.ts` (`TicketListItem.closedAt?: string`), `server/tabs.test.mjs` (the board test now expects lanes), `server/ui-fixture.mjs` (`landed: true` writes a `(landed) <sha>` History line; `uat: 'required'` writes `uat:\n  default: required`)
- Delete: `ui/src/pages/ProjectBoard.tsx`, `ProjectBoard.css`
- Test: `server/ui-kanban.test.mjs` (create)

**Interfaces:**
- Consumes: `LANES`, `sortCards`, `sortDone`, `planMove`, `moveTargets`, `matchesFind`, `TYPE_FILTERS`, `DONE_WINDOW_HOURS`, `MOVE_TOAST_MS`, `DONE_EMPTY` (Tasks 6, 9); `useToast` and `useProject` (Task 5); `postStatus` (existing; `agent` = `useIdentity().alias`, `comment: { text }` on a backward move, never `remaining`); `announceProjectsChanged` (existing; refreshes tab and head counts); `Modal` (existing, for the reason dialog); `relativeTime` (for "closed 3h ago").
- Produces:
  - `useBoardTickets(key): { tickets: TicketListItem[]; loading: boolean; error: string | null; reload(): void }` calls `getTickets(key, { closedWithinHours: DONE_WINDOW_HOURS })`. It reloads on mount, window `focus`, `PROJECTS_CHANGED_EVENT` and after every move attempt. That reload is the only way a Done card ages off; no interval.
  - `useBoardMoves(key, reload): { laneOf(t: TicketListItem): string; request(t: TicketListItem, to: string): void; reasonFor: { ticket: TicketListItem; to: string } | null; confirm(text: string): void; cancel(): void }`.
    - `request` runs `planMove`: `'direct'` writes at once, `'needs-reason'` opens the dialog, `'none'` and `'refused-done'` do nothing.
    - While a write runs, `laneOf` returns the target lane (optimistic).
    - On a refusal it returns the card to its lane and shows `ApiError.message` verbatim in a toast that stays until dismissed.
    - On success it shows `"<id> moved to <lane label>"` for `MOVE_TOAST_MS`, then calls `reload()` and `announceProjectsChanged()`.
  - `KanbanCard({ ticket, movable = true, ... })`: with `movable: false` the card neither drags nor shows Move (Done cards, and All boards in Task 16). Each card carries `data-id="<ticket id>"`; each column carries `data-st="<status>"`.
  - `ReasonDialog({ ticketId, toLabel, onCancel, onConfirm(text: string) })` sits in the existing `Modal`, inside a `.reason` wrapper. It has the title "Send <id> back to <lane>?", a required textarea labelled "What needs to change", and the buttons Cancel and Move (Move is disabled until the text is non-blank).
  - The narrow lane shown is held in the address as `?lane=` (default `review`).

- [ ] **Step 1: Write the failing test file.** Fixture:
  - KAN (no sign-off): T001 todo high; T002 todo critical; T003 doing; T004 doing with `landed: true`; T005 review; T006 archived done, closed 1 h ago; T007 archived done, closed 30 h ago.
  - SGN (`uat: 'required'`): T001 doing, with no evidence.
  - EMD: no done tickets.

```js
test('1500: four lanes with counts, cards by priority then id, Done holds only the last day with its age', async () => {
  const { text, measured } = await page('/p/KAN/kanban', { width: 1500, until: 'Waiting on you', measure: layoutProbe(['.kcol[data-st="todo"] .kcard .tid']) });
  assert.match(text, /To do\s*2[\s\S]*In progress\s*2[\s\S]*Waiting on you\s*1[\s\S]*Done\s*1/);
  assert.deepEqual(measured.boxes['.kcol[data-st="todo"] .kcard .tid'].map((b) => b.text), ['KAN-T002', 'KAN-T001']);
  assert.match(text, /closed 1h ago/); assert.doesNotMatch(text, /KAN-T007/); noCodes(text, 'the board');
});
test('an empty Done lane says so', async () => assert.match((await page('/p/EMD/kanban?lane=done', { width: 390, until: 'Done' })).text, /Nothing closed in the last day/));
test('390: four lane buttons fill the width, each at least 44px tall and inside the screen; one lane shows', async () => {
  const [v] = await renderWidths(browser, url('/p/KAN/kanban'), [390], { until: 'Waiting on you', measure: layoutProbe(['.lanes button', '.kb .panel']) });
  assert.equal(v.measured.boxes['.lanes button'].length, 4);
  assertInside(v.measured, '.lanes button'); assert.ok(v.measured.boxes['.lanes button'].every((b) => b.height >= 44));
  assert.equal(v.measured.boxes['.kb .panel'].length, 1); assertNoOverflow(v.measured);
});
test('every card outside Done is draggable', async () => {
  const COUNTS = "({ drag: document.querySelectorAll('.kcol:not([data-st=\"done\"]) .kcard[draggable=\"true\"]').length, all: document.querySelectorAll('.kcol:not([data-st=\"done\"]) .kcard').length })";
  const { measured } = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', measure: COUNTS });
  assert.equal(measured.drag, measured.all); assert.ok(measured.all > 0);
});
test('a forward drag writes at once and toasts', async () => {
  const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', actions: [dragTo('[data-id="KAN-T001"]', '.kcol[data-st="doing"]'), waitForText('KAN-T001 moved to In progress')] });
  assert.deepEqual(r.results.slice(-1), [true]);
  assert.equal(await statusOf('KAN', 'KAN-T001'), 'doing');   // GET /api/projects/KAN/tickets
});
test('a backward drag asks why; Cancel puts it back and writes nothing; a reason moves it', async () => {
  const cancel = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T005', actions: [dragTo('[data-id="KAN-T005"]', '.kcol[data-st="doing"]'), waitForText('What needs to change'), clickText('.reason button', 'Cancel'), "document.querySelector('[data-id=\"KAN-T005\"]').closest('.kcol').dataset.st"] });
  assert.equal(cancel.results.at(-1), 'review'); assert.equal(await statusOf('KAN', 'KAN-T005'), 'review');
  await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T005', actions: [dragTo('[data-id="KAN-T005"]', '.kcol[data-st="doing"]'), typeInto('.reason textarea', 'tighten the copy'), clickText('.reason button', 'Move'), waitForText('KAN-T005 moved to In progress')] });
  assert.equal(await statusOf('KAN', 'KAN-T005'), 'doing');
  assert.match(JSON.stringify((await (await fetch(url('/api/projects/KAN/tickets/KAN-T005'))).json()).data.comments), /tighten the copy/);
});
test('Done takes no drops and its cards do not drag or offer Move', async () => {
  const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T003', actions: [dragTo('[data-id="KAN-T003"]', '.kcol[data-st="done"]'), 'new Promise((r) => setTimeout(r, 1500))'], measure: "({ drag: document.querySelector('[data-id=\"KAN-T006\"]').getAttribute('draggable'), mv: !!document.querySelector('[data-id=\"KAN-T006\"] .mv') })" });
  assert.equal(await statusOf('KAN', 'KAN-T003'), 'doing'); assert.notEqual(r.measured.drag, 'true'); assert.equal(r.measured.mv, false);
});
test('a refused move snaps back and shows the server\'s message', async () => {
  const sgn = await page('/p/SGN/kanban', { width: 1500, until: 'SGN-T001', actions: [dragTo('[data-id="SGN-T001"]', '.kcol[data-st="review"]'), waitForText('evidence floor: cannot move')] });
  assert.deepEqual(sgn.results.slice(-1), [true]); assert.equal(await statusOf('SGN', 'SGN-T001'), 'doing');
  const landed = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T004', actions: [dragTo('[data-id="KAN-T004"]', '.kcol[data-st="todo"]'), typeInto('.reason textarea', 'redo it'), clickText('.reason button', 'Move'), waitForText('landed commit(s) are recorded')] });
  assert.deepEqual(landed.results.slice(-1), [true]); assert.equal(await statusOf('KAN', 'KAN-T004'), 'doing');
});
test('the Move menu (narrow) moves a card to another lane and never offers Done', async () => {
  const r = await page('/p/KAN/kanban?lane=todo', { width: 390, until: 'KAN-T002', actions: [click('[data-id="KAN-T002"] .mv'), "[...document.querySelectorAll('[data-id=\"KAN-T002\"] .mvmenu button')].map((b) => b.textContent)", clickText('[data-id="KAN-T002"] .mvmenu button', 'In progress'), waitForText('KAN-T002 moved to In progress')] });
  assert.deepEqual(r.results[1], ['In progress', 'Waiting on you']); assert.equal(r.results.at(-1), true);
});
```

- [ ] **Step 2: Build, then Run `server/ui-kanban.test.mjs`; see it fail** (the route still renders the old board).
- [ ] **Step 3: Implement** to `panels.css` lines 71-109: `.tool`, `.seg`, `.kb` (one column, then four at ≥900), `.kc` scrolling lists, `.kcard`, `.kcard.drag`, `.kcol.over`, `.mv` (shown <900), `.mvmenu`, `.lanes` (sticky lane buttons <900), `.kh` lane head.
  - **Overrides:** type chips are neutral (`kit.css:142` `.chip` only; drop the `.chip.bug/.feature/.tech-debt` colors). The priority edge shows only for critical (`--crit`) and high (`--dim`), none for others (spec §4, "Apply the Overview's attention rules"). The lane head marker uses status colors (todo, doing, lamp for Waiting on you, done). The toast has no Undo (`proto-drag.js` Undo and its 7000 ms timer are dropped). The empty Done lane reads `DONE_EMPTY`, not the mockup's archive line.
  - Drag is native HTML5 `draggable` on non-Done cards. Drop targets are `.kcol` (wide) and `.lanes button` (narrow); Done never calls `preventDefault` on `dragover`. Touch long-press drag relies on the browser's own support for `draggable`, and the Move menu is the fallback. A pointer-event drag is built only if Chris finds long-press unreliable at UAT (see the questions).
  - Toolbar: the type filter (`TYPE_FILTERS`) and the find box filter the cards in every lane; lane counts show the filtered count.
- [ ] **Step 4: Build, then Run `server/ui-kanban.test.mjs`, `server/tabs.test.mjs` and `server/closed-tickets.test.mjs`, then Check the build.** Expected: `# fail 0` in each.
- [ ] **Step 5: Commit** the source, the deleted `ProjectBoard.*`, the tests, `server/ui-fixture.mjs`, `ui/dist`. **Landing 3 is done:** Chris can drag cards and see the last day's closes on Done.

---

## Landing 4: Questions and Mentions

### Task 11: One Questions component, project fixed in a tab and free on the top bar page

**Files:**
- Create: `ui/src/screens/questions/QuestionsScreen.tsx`, `QuestionFilters.tsx`, `QuestionList.tsx`, `QuestionThread.tsx`, `Questions.css`
- Modify: `ui/src/App.tsx` (`/questions` gets `<QuestionsScreen />`; `/p/:key/questions` gets `<QuestionsScreen fixedProject={{ name: project.name, label: project.displayName }} />`)
- Delete: `ui/src/pages/Questions.tsx`, `Questions.css`
- Test: `server/ui-questions-mentions.test.mjs` (create); re-run `server/questions-pages.test.mjs`, `server/questions.test.mjs`

**Interfaces:**
- Consumes: `getQuestions`, `markQuestionsSeen`, `useQuestionCounts`, `Pager`, `Highlight` (all existing); `useProject` (Task 5).
- Produces: `QuestionsScreen({ fixedProject?: { name: string; label: string } })`.
  - With `fixedProject` there is no project control, and every request sends `project: fixedProject.name` (the folder name). Without it a project select lists `QuestionsView.projects` by `label`.
  - The filter buttons are All (`status` empty: not dismissed), Open (`open`), New answers (`unseen`) and Answered (`answered`). A `status` value in the address outside those four (for example `all`) still passes through to the server, with no button marked.
  - Selection lives in `?sel=<id>`. Search, page and size stay in the address as today. The seen dwell (8 s) is kept.
- Markup hooks kept for the existing tests: `.questions-filters input`, `.question-words`, the `Pager` markup (`.pager-size`, "1 to 25 of N"), "Earlier answers".

- [ ] **Step 1: Write the failing tests.** Fixture, through `addQuestion`/`answerQuestion` as `tabs.test.mjs` does: AYD has "alpha question one" (answered) and "alpha question two" (open); BWK has "beta question" (open). `Q1` is the first one's id.

```js
test('a project tab lists only its own questions, with four filters and no project control', async () => {
  const { text, html } = await page('/p/AYD/questions', { width: 1500, until: 'question-words' });
  assert.match(text, /All[\s\S]*Open[\s\S]*New answers[\s\S]*Answered/); assert.doesNotMatch(text, /beta question/);
  assert.doesNotMatch(html, /<select[^>]*project/); noCodes(text, 'project questions');
});
test('wide: list left and thread right; narrow: the thread opens under the chosen row', async () => {
  const [narrow, wide] = await renderWidths(browser, url('/p/AYD/questions?sel=' + Q1), [390, 1500], { until: 'question-words', measure: layoutProbe(['.qm .qlist', '.qm .thread', '.inl']) });
  assert.ok(wide.measured.boxes['.qm .qlist'][0].right <= wide.measured.boxes['.qm .thread'][0].left);
  assert.equal(narrow.measured.boxes['.qm .thread'].length, 0); assert.equal(narrow.measured.boxes['.inl'].length, 1);
  for (const v of [narrow, wide]) assertNoOverflow(v.measured);
});
test('the top bar page filters by project, by proper name', async () => {
  const all = await page('/questions', { width: 1500, until: 'question-words' });
  assert.match(all.text, /Alpha Yard[\s\S]*Beta Works|Beta Works[\s\S]*Alpha Yard/); noCodes(all.text, 'questions page');
  const beta = await page('/questions?project=beta-works', { width: 1500, until: 'question-words' });
  assert.match(beta.text, /beta question/); assert.doesNotMatch(beta.text, /alpha question/);
});
```

- [ ] **Step 2: Build, then Run `server/ui-questions-mentions.test.mjs`; see it fail.**
- [ ] **Step 3: Implement** to `panels.css` lines 111-128 (`.qm` one column, then `minmax(300px,400px) minmax(0,1fr)` at ≥900; `.thread`, `.ask`, `.ans`, `.inl`, `.qrow.sel`). **Overrides:** `.stat.open` and `.ans.none` use `--dim`/`--line`, not amber; the "NEW ANSWER" mark (`proto-pages.js`, `.kind.question` amber) becomes an ink dot plus a bold title.
- [ ] **Step 4: Build, then Run `server/ui-questions-mentions.test.mjs`, `server/questions-pages.test.mjs`, `server/questions.test.mjs`, `server/tabs.test.mjs`.** Expected: `# fail 0` in each. Change an existing assertion only where the spec changes the screen (the status select becomes buttons), and say so in the commit message.
- [ ] **Step 5: Commit** the source, the deleted `pages/Questions.*`, the tests, `ui/dist`.

### Task 12: One Mentions component, project fixed in a tab and free on the top bar page

**Files:**
- Create: `ui/src/screens/mentions/MentionsScreen.tsx`, `MentionCard.tsx`, `Mentions.css`
- Modify: `ui/src/App.tsx`, `ui/src/services/api.ts` (`ackAllMentions(opts?: { agent?: string; project?: string })`, sending `project` in the body as `server/routes/mentions.mjs:25` reads it)
- Delete: `ui/src/pages/Mentions.tsx`, `Mentions.css`
- Test: `server/ui-questions-mentions.test.mjs`

**Interfaces:**
- Consumes: `getMentions({ project })`, `ackMention`, `ackAllMentions({ project })`, `announceMentionsChanged` (existing); `useProject`.
- Produces: `MentionsScreen({ fixedProjectKey?: string })`.
  - Filters: All and Unread (client side).
  - "Mark all read" acks only the fixed project in a tab, or the chosen one on the top bar page (all when none is chosen).
  - The top bar page offers a project select from `MentionsResponse.projects` by `name` (the display name).
  - Each card has Open ticket (`/p/:key/t/:id#comment-<n>`) and, when unread and writable, Mark read.

- [ ] **Step 1: Write the failing tests** (mentions posted through the comment endpoint, two on AYD and one on BWK):

```js
test('a project tab lists only its mentions; Mark all read clears that project and leaves the others', async () => {
  await page('/p/AYD/mentions', { width: 1500, until: 'Mark all read', actions: [clickText('button', 'Mark all read'), waitForText('0 unread')] });
  const all = await (await fetch(url('/api/mentions'))).json();
  assert.equal(all.data.projects.find((p) => p.key === 'AYD').unread, 0); assert.equal(all.data.projects.find((p) => p.key === 'BWK').unread, 1);
});
test('cards: one column at 390, two at 1000, three at 1500, nothing overflows', async () => {
  const views = await renderWidths(browser, url('/mentions'), [390, 1000, 1500], { until: 'mcard', measure: layoutProbe(['.mg .mcard']) });
  assert.deepEqual(views.map((v) => new Set(v.measured.boxes['.mg .mcard'].map((b) => Math.round(b.left))).size), [1, 2, 3]);
  for (const v of views) assertNoOverflow(v.measured);
});
test('the top bar page filters by project, by proper name', async () => {
  const { text } = await page('/mentions', { width: 1500, until: 'mcard' });
  assert.match(text, /Alpha Yard/); assert.match(text, /Beta Works/); noCodes(text, 'mentions page');
});
```

The three-column test needs at least three mentions on the top bar page; the fixture posts three.

- [ ] **Step 2: Build, then Run `server/ui-questions-mentions.test.mjs`; see the new tests fail.**
- [ ] **Step 3: Implement** to `panels.css` lines 129-134 (`.mg`, `.mcard`). The three-column threshold follows the spec's 1250 breakpoint (the mockup uses 1500; see the questions). **Override:** `.mcard.unread` uses `box-shadow: inset 3px 0 0 var(--ink)`, not amber.
- [ ] **Step 4: Build, then Run `server/ui-questions-mentions.test.mjs` and `server/tabs.test.mjs`, then Check the build.** Expected: `# fail 0` in each.
- [ ] **Step 5: Commit** the source, the deleted `pages/Mentions.*`, the tests, `ui/dist`. **Landing 4 is done:** Chris can read questions and mentions per project and across projects.

---

## Landing 5: Settings tab and Home

### Task 13: Settings tab

**Files:**
- Create: `ui/src/screens/settings/SettingsScreen.tsx`, `DisplayTitleCard.tsx`, `PinCard.tsx`, `TaxonomyCard.tsx`, `IdentityCard.tsx`, `Settings.css`
- Modify: `ui/src/App.tsx` (`/p/:key/settings` renders `SettingsScreen`), `server/tabs.test.mjs` (replace the 'Alpha Yard settings' heading assertion)
- Delete: `ui/src/pages/ProjectSettings.tsx`, `ProjectSettings.css`
- Test: `server/ui-settings-home.test.mjs` (create)

**Interfaces:**
- Consumes: `useProject`, `useTabs().togglePin` (pin state from `useTabs().tabs`), `patchProject` + `announceProjectsChanged` (the save flow of today's `ProjectSettings.tsx:32-47`, moved, not rewritten).
- Produces: five cards.
  - Display title: input `maxLength` 48, Save, the server's message on a refusal.
  - Project tab: a switch reading "Pinned" or "Not pinned" (`panels.css` `.sw`).
  - Ticket types: `project.types` chips.
  - Priorities: `project.priorities` chips with the priority edge.
  - Identity: the folder name `project.name`. The project key does not appear (KIT-D186; see the questions).

- [ ] **Step 1: Write the failing tests:**

```js
test('settings: five cards, a rename shows on the tab and head at once', async () => {
  const NAMES = "[document.querySelector('.ptab.active .nm').textContent, document.querySelector('.phead h1').textContent]";
  const r = await page('/p/AYD/settings', { width: 1500, until: 'Display title', actions: [typeInto('.sec input[type=text]', 'Alpha Yard Two'), clickText('.sec button', 'Save'), waitForText('Saved'), NAMES] });
  assert.deepEqual(r.results.at(-1).map((s) => s.trim()), ['Alpha Yard Two', 'Alpha Yard Two']);
  assert.equal(r.html.match(/class="sec"/g).length, 5);
  await fetch(url('/api/projects/AYD'), { method: 'PATCH', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ displayName: 'Alpha Yard' }) });
});
test('the pin switch pins and unpins the tab', async () => {
  const PINS = "JSON.parse(localStorage.getItem('kit:pinned-project-tabs') || '[]')";
  const r = await page('/p/BWK/settings', { width: 1500, until: 'Display title', beforeLoad: "localStorage.removeItem('kit:pinned-project-tabs')", actions: [click('.sw'), PINS, click('.sw'), PINS] });
  assert.deepEqual([r.results[1], r.results[3]], [['BWK'], []]);
});
test('cards: 1, 2 and 3 columns at 390, 1000 and 1500; no project code on the page', async () => {
  const views = await renderWidths(browser, url('/p/AYD/settings'), [390, 1000, 1500], { until: 'Display title', measure: layoutProbe(['.set .sec']) });
  assert.deepEqual(views.map((v) => new Set(v.measured.boxes['.set .sec'].map((b) => Math.round(b.left))).size), [1, 2, 3]);
  for (const v of views) { assertNoOverflow(v.measured); noCodes(v.text, 'settings'); }
});
```

- [ ] **Step 2: Build, then Run `server/ui-settings-home.test.mjs`; see it fail** (the route still renders the old page).
- [ ] **Step 3: Implement** to `panels.css` lines 136-147 (`.set`, `.sec`, `.sw`), with the 1250 breakpoint for three columns. The Save flow shows "Saved" on success, as today.
- [ ] **Step 4: Build, then Run `server/ui-settings-home.test.mjs` and `server/tabs.test.mjs`.** Expected: `# fail 0` in each.
- [ ] **Step 5: Commit** the source, the deleted `pages/ProjectSettings.*`, the tests, `ui/dist`.

### Task 14: Home, the cross-project waiting board in masonry columns

**Files:**
- Create: `ui/src/screens/home/HomeScreen.tsx`, `HomePanel.tsx`, `Home.css`
- Modify: `ui/src/App.tsx` (`/` renders `HomeScreen`), `server/waiting-board.test.mjs` (selectors only)
- Delete: `ui/src/pages/WaitingBoard.tsx`, `WaitingBoard.css`
- Test: `server/ui-settings-home.test.mjs`, `server/waiting-board.test.mjs`, `server/tabs.test.mjs` (start page)

**Interfaces:**
- Consumes: `getWaiting`; `getProjects` (to map `WaitingGroup.project`, a folder name, to its key and hue; fall back to `keyFromId` of the first item id); `QuestionsBanner` (kept); `projectColor`.
- Produces: one panel per project, with the `--h` hue dot, `label`, item count and the newest five items behind "Show all N" / "Show the newest 5", as today.
  - The panel head (`.home .panel h2 a`) opens the project's tab (`/p/:key`).
  - The summary line "N items across M projects" and the row of project names that jumps to a group stay; the spec does not drop them.
  - A quiet "All boards" link in the page head keeps `/all` reachable. The top bar has no entry for it; see the questions.

- [ ] **Step 1: Write the failing tests:**

```js
test('Home: panels of 340px columns, as many as fit; each head opens its project tab', async () => {
  const [narrow, wide] = await renderWidths(browser, url('/'), [390, 1500], { until: 'across', measure: layoutProbe(['.home .panel']) });
  assert.equal(new Set(narrow.measured.boxes['.home .panel'].map((b) => Math.round(b.left))).size, 1);
  assert.ok(new Set(wide.measured.boxes['.home .panel'].map((b) => Math.round(b.left))).size >= 2);
  for (const v of [narrow, wide]) assertNoOverflow(v.measured);
});
test('a panel head opens its project tab', async () => {
  const r = await page('/', { width: 1500, until: 'across', actions: [clickText('.home .panel h2 a', 'Alpha Yard'), 'location.pathname'] });
  assert.equal(r.results.at(-1), '/p/AYD'); assert.match(r.html, /class="ptab[^"]*active/);
});
```

- [ ] **Step 2: Build, then Run `server/ui-settings-home.test.mjs`; see the Home tests fail.**
- [ ] **Step 3: Implement** to `panels.css` lines 149-155 (`.home` `column-width:340px; column-gap:10px`; `.panel` `break-inside: avoid`). **Override:** `.kind.question` is `--dim`, not amber.
- [ ] **Step 4: Build, then Run `server/ui-settings-home.test.mjs`, `server/waiting-board.test.mjs` and `server/tabs.test.mjs`, then Check the build.** Expected: `# fail 0` in each. `waiting-board.test.mjs` keeps its assertions; only markup selectors change.
- [ ] **Step 5: Commit** the source, the deleted `pages/WaitingBoard.*`, the tests, `ui/dist`. **Landing 5 is done:** Chris can use the Settings tab and the new Home.

---

## Landing 6: restyle the undesigned pages, delete the old UI

### Task 15: Ticket detail and the user menu on the new tokens

**Files:**
- Modify: `ui/src/pages/TicketDetail.tsx` + `.css`, `ui/src/components/ticket/*.css` and `*.tsx` (class names onto the tokens); `ui/src/components/nav/Dropdown.tsx` + `.css` move to `ui/src/shell/Dropdown.tsx` + `.css` (its only user is `UserMenu`); `server/tabs.test.mjs`
- Test: `server/tabs.test.mjs`

**Interfaces:**
- Consumes: tokens (Task 3); the `.btn`/`.chip`/`.tid` shared styles.
- Produces: no new interfaces. This restyles, it does not redesign (spec "Not designed"); every control and its behavior stay, except one: the "Accept & close" button (`ui/src/lib/status.ts:32`, the `to: 'done'` entry of `StatusControls`) is removed, because closing stays out of the web UI (Chris, 2026-12-09). The test adds `assert.ok(!v.text.includes('Accept & close'))`.

- [ ] **Step 1: Write the failing test** in `tabs.test.mjs`:

```js
test('the ticket page sits on the new tokens and fits at 390 and 1500', { skip: !browser }, async () => {
  const STYLE = "({ ground: getComputedStyle(document.body).backgroundColor, font: getComputedStyle(document.querySelector('.ticket-detail h1')).fontFamily })";
  const views = await renderWidths(browser, url('/p/AYD/t/AYD-T001'), [390, 1500], { until: 'alpha ticket 1', measure: `({ ...${layoutProbe(['.ticket-detail button'])}, style: ${STYLE} })` });
  for (const v of views) {
    assertNoOverflow(v.measured); assertInside(v.measured, '.ticket-detail button');
    assert.match(v.text, /Alpha Yard/); noCodes(v.text, 'the ticket');
    assert.equal(v.measured.style.ground, 'rgb(227, 232, 237)'); assert.match(v.measured.style.font, /Hanken Grotesk/);
  }
});
```

The Task 3 user-menu test covers the moved `Dropdown` unchanged. `layoutProbe` returns an expression, so the measure merges its value with the style read. If `TicketDetail` has no `.ticket-detail` root, add one in this task.

- [ ] **Step 2: Build, then Run `server/tabs.test.mjs`; see the new ticket test fail** (old fonts and old classes).
- [ ] **Step 3: Restyle** the ticket page, its components and the dropdown onto the tokens; move `Dropdown` into `ui/src/shell/`.
- [ ] **Step 4: Build, then Run `server/tabs.test.mjs`.** Expected: `# fail 0`.
- [ ] **Step 5: Commit** the restyled files, the moved `Dropdown`, `server/tabs.test.mjs`, `ui/dist`.

### Task 16: All boards on the new card, then delete the old components and CSS

**Files:**
- Modify: `ui/src/pages/AllBoards.tsx` + `.css`; `ui/src/components/ProjectSection.tsx` + `.css` (render `KanbanColumn` and `KanbanCard` from Task 10 with `movable: false`); `ui/src/styles/tokens.css` (remove the old-token aliases); `ui/src/index.css`; `ui/src/App.css`
- Delete: `ui/src/components/KanbanBoard.tsx`, `KanbanBoard.css`; `components/Badge.*` if `q code "Badge" --path ui/src` shows no user; any CSS class with no user left
- Test: `server/tabs.test.mjs`

**Interfaces:**
- Consumes: `KanbanColumn`, `KanbanCard` (Task 10).
- Produces: one card component for every board.

- [ ] **Step 1: Write the failing test** in `tabs.test.mjs`:

```js
const VIEWS = ['/', '/all', '/questions', '/mentions', '/p/AYD', '/p/AYD/kanban', '/p/AYD/questions', '/p/AYD/mentions', '/p/AYD/settings', '/p/AYD/t/AYD-T001'];
test('every view at 390 and 1500: no overflow, no project code, amber only where allowed', { skip: !browser }, async () => {
  for (const path of VIEWS) {
    const views = await renderWidths(browser, url(path), [390, 1500], { until: 'class="top"', measure: `({ ...${layoutProbe([])}, amber: ${amberOutside(AMBER_ALLOWED)} })` });
    for (const v of views) { assertNoOverflow(v.measured); noCodes(v.text, `${path} at ${v.width}`); assert.deepEqual(v.measured.amber, [], `${path} at ${v.width}`); }
  }
});
test('All boards uses the shared card and lists every project with its open count', { skip: !browser }, async () => {
  const { text, html } = await page('/all', { until: '6 open' });
  assert.match(text, /Alpha Yard\s+6 open/); assert.match(html, /class="kcard/); assert.doesNotMatch(html, /class="ticket-card/);
});
```

- [ ] **Step 2: Build, then Run `server/tabs.test.mjs`; see the two new tests fail** (All boards is still on the old card).
- [ ] **Step 3: Implement** All boards on the shared card, remove the token aliases, and delete the old files.
- [ ] **Step 4: Verify that no old name is left:** `q code "KanbanBoard" --path ui/src`, `q code "--surface" --path ui/src` and `q code "navbar" --path ui/src` give no hits, and `q file "ui/src/pages/*"` lists only `AllBoards.*` and `TicketDetail.*`.
- [ ] **Step 5: Build, then Run `server/tabs.test.mjs` and `server/ui-kanban.test.mjs`** (the shared card changed), **then Check the build.** Expected: `# fail 0` in each.
- [ ] **Step 6: Commit** the modified and deleted files, `server/tabs.test.mjs`, `ui/dist`. **Landing 6 is done:** the old UI is gone.

---

## Calls made on the plan's open points (Claude's, reversible, flagged for Chris's UAT)

Each call below is already carried by the task that owns it.

1. **Project code:** left out of the head and Settings (KIT-D186).
2. **Component tests:** no new runner; browser measurements plus node tests.
3. **Done age-off:** a card drops off on load, focus or after a move; no polling (KIT-D187).
4. **Landed-commits refusal:** fixed in Task 8 step 5; a refused move writes nothing.
5. **"Accept & close" on ticket detail:** removed in Task 15 (closing stays out of the web UI).
6. **Three columns for Mentions and Settings:** 1250, as the spec says.
7. **All boards:** a quiet link on Home.
8. **Type filter:** the spec's fixed list (All, bug, feature, tech-debt).
9. **Waiting badge:** counts review tickets, as the plan's tasks build it; UAT checks it against Home.
10. **Status words:** the lane names apply everywhere from landing 2 on.
11. **Counts:** two requests in all.
12. **Amber:** also on the Kanban Waiting on you lane marker, as the tasks build it; UAT checks it against Chris's rule (top bar badges and the Overview panel only).
13. **Touch drag:** browser long-press plus the Move menu; a pointer-event drag only if UAT finds it unreliable.

---

## Self-review (run; fixes applied inline)

1. **Spec coverage.**
   - §1 navigation: Tasks 3-4 (top bar, tabs, pin/close, picker, switcher, scroll keeping).
   - §2 head and sub-routes: Task 5.
   - §3 Overview: Tasks 6-7.
   - §4 Kanban (lanes, sort, Done window, moves, no Undo, reason dialog, landed-commit message, card styling): Tasks 8-10.
   - §5: Tasks 11-12. §6: Task 13. §7: Task 14.
   - §8 theme: Tasks 2-3.
   - §9 tokens, fonts, breakpoints, targets: Global Constraints and Tasks 3-5.
   - Server and data: Task 8. Project filters: Tasks 11-12. Per-project counts: Task 4.
   - Proof: node tests (Tasks 2, 6, 9); browser tests at 390 and 1500 in every UI task; the `browser-dom.mjs` extension (Task 1).
   - Landing order: six landings. Not designed: Tasks 15-16.
   - Gaps fixed: old nav deletion added to Task 4; `SettingsMenu` removal moved to Task 3 with the `SecondaryNav` edit; `viewportHeight` added to the Task 1 probe for the Task 7 fill-height test.
2. **Step scan.** The first pass failed, and these fixes were made:
   - Several tasks had three steps on one checkbox, and run steps gave no command. A run convention was added to Global Constraints ("Build", "Run `<file>`", "Check the build", each with its pass output), every run step now names its files and expected result, and the combined steps in Tasks 2, 6, 9, 13, 14, 15 and 16 were split.
   - Comment-only test stubs (Tasks 4, 5, 6, 7, 8, 10, 11, 12, 13, 15) now carry assertions with the spec's values.
   - The Task 3 theme test assumed the host's color scheme. Task 1 now pins it with `colorScheme`, and Task 3 tests System flipping live.
   - Task 3 would have broken the old dropdown test through `UserMenu`'s `Dropdown`; the test is retargeted.
   - The Task 7 amber test would have failed on the spec's amber summary segment. The allow-list (`AMBER_ALLOWED`) now holds it and is shared with Task 16's every-view check.
   - The Task 8 edge test depended on the clock; it now calls `fetchClosedTickets` with a fixed `since`.
   - Task 2 now builds, because its `.mjs`/`.d.ts` files are in the source hash.
   - The remaining code bodies are pinned by the spec (hue fold, window SQL shape).
3. **Type consistency.**
   - `useTabs()` (Task 4) is used by Tasks 5 and 13 with the same fields.
   - `getTickets(key, opts)` changes shape in Task 10, where its last string-taking caller (`ProjectBoard`) is deleted and `ProjectSection` and `useOverviewData` are updated in the same task.
   - `getMentions(opts)` changes in Task 7, with its callers (including `useProjectCounts`).
   - `KanbanCard` `movable` is defined in Task 10 and used in Task 16.
   - `LANES`/`sortCards` come from Task 6; `planMove`/`moveTargets` from Task 9.
4. **Review Focus.** Each of the five lines has a named test in its owning task; line 1 now also has the blank-run test after a close.
5. **Proportion.** Code blocks are test assertions and signatures. Bodies are left to the implementer, except the hue fold and the window SQL shape, which the spec and the data pin.
