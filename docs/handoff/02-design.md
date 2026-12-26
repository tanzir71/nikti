# 02 · Design

## Where the design lives

- Figma file: https://www.figma.com/design/z8lrpCHBAq2lxz0wSUeSXh (drafts of the Lameh Design team). The file is still titled "Fin Desk" in the drafts list; everything inside it says Nikti.
- PNG exports of every screen at 1440 × 900: `design/screens/`. Use these when a session has no Figma access.
- Tokens: `design/tokens.json` (same values as the Figma variable collections `Color` and `Size` and the local text styles).

The file is built from variables, text styles and components, so any frame can be switched to dark by setting the `Color` collection mode to Dark. `02b-thread-and-evidence-dark.png` is that switch applied to screen 02 with no other change. Build the app the same way: every colour comes from a token, and dark is a second set of values.

## Pages and node IDs

| Page | Frame | Node ID | Export |
|---|---|---|---|
| Cover | Cover | `18:2` | `cover.png` |
| Foundations | Colour · light, Colour · dark (every colour variable as a swatch) | `20:3096`, `20:3222` | |
| Foundations | Type (every text style with a sample) | `20:3348` | |
| Foundations | Icons (86 Lucide icons as components) | `3:2` | |
| Foundations | Components (buttons, chips, cite, tag, kbd, segments, search, toggles, checkbox, brand) | `4:2` | `components-base.png` |
| Foundations | Shell/Sidebar component | `5:8` | `component-sidebar.png` |
| App · core screens | 01 Desk | `6:2` | `01-desk.png` |
| App · core screens | 02 Thread and evidence | `7:361` | `02-thread-and-evidence.png` |
| App · core screens | 02b Thread and evidence · dark | `18:3014` | `02b-thread-and-evidence-dark.png` |
| App · core screens | 03 Claims ledger | `8:625` | `03-claims-ledger.png` |
| App · core screens | 04 Watchlist | `8:1082` | `04-watchlist.png` |
| App · core screens | 05 Library | `10:1130` | `05-library.png` |
| App · core screens | 06 Company page | `10:1552` | `06-company-page.png` |
| App · core screens | 07 Report | `12:1569` | `07-report.png` |
| App · core screens | 08 Workflow builder | `12:1946` | `08-workflow-builder.png` |
| App · core screens | 09 Graph | `13:2063` | `09-graph.png` |
| App · core screens | 10 Settings · This device | `13:2457` | `10-settings-this-device.png` |
| App · core screens | 11 First run | `14:2531` | `11-first-run.png` |
| App · calls and agent | 12 Call plan and approval | `15:2` | `12-call-plan-and-approval.png` |
| App · calls and agent | 13 Live call | `15:547` | `13-live-call.png` |
| App · calls and agent | 14 Listen to a webcast | `16:610` | `14-listen-to-a-webcast.png` |
| App · calls and agent | 15 Pilot, voice and screen agent | `16:990` | `15-pilot.png` |
| Landing page | Landing page · desktop 1440 | `17:2` | `landing-page.png` |
| Names | Names | `19:367` | `names.png` |

To read a frame with the Figma MCP server: `get_design_context` or `get_screenshot` with file key `z8lrpCHBAq2lxz0wSUeSXh` and the node ID above.

## Screen to milestone map

| Screen | Milestone |
|---|---|
| Sidebar shell, base components, light and dark | M1 |
| 01 Desk, 02 Thread and evidence | M2 |
| 03 Claims ledger, 04 Watchlist, 06 Company page | M3 |
| 05 Library, 07 Report | M4 |
| 08 Workflow builder, 09 Graph | M5 |
| 10 Settings, 11 First run | M6 |
| 12 Call plan, 13 Live call, 14 Listen | M7 |
| 15 Pilot | M8 |
| Landing page | M9 |

## Visual language

- **Ground and surfaces.** Flat. The sidebar and page ground use `bg/canvas`; the working area is `bg/surface`; side panels and table heads use `bg/raised`. Separation is by 1 px borders (`border/subtle`, `border/default`), not by shadows. No glass, blur, grain or gradients.
- **Colour is state.** Ink and greys carry the interface. Cobalt (`accent/*`) marks selection, links, citations and "needs you". Green, amber, red and grey are reserved for the four verdicts and for check results. `signal/live` is only for a live call or recording.
- **Type.** IBM Plex Sans for the interface, IBM Plex Mono for figures, tickers, times, hashes and the small caps meta line, IBM Plex Serif only inside report documents. Default body is 13/20. Nothing in the app is larger than 20 px except KPI figures and the first-run heading. No italics anywhere.
- **Density.** Controls are 28 px high (32 for the large search field), nav rows 28, table rows 40 to 46, chips 20, citation markers 16. Padding inside cards is 12 to 16; page padding is 24 to 32. Keep the number of elements low and the space around them generous.
- **Radius.** 4 for chips and tags, 6 for controls and nav rows, 8 for cards inside panels, 10 to 12 for large cards and the window. Pills only for starter chips and follow-ups.
- **Icons.** Lucide (already a dependency, ISC), 16 px in rows, 14 px in buttons and inline, 12 px for chevrons. Stroke 1.75 on the 24 grid.
- **Evidence kinds.** A filled dark dot is a filed figure, a filled grey dot a company statement, an outlined dot a model reading, a dashed dot "not in what we have". Use the same four marks in evidence lists, cause chains and the graph legend (solid line for a register or filing, dashed for a model reading).

## Shell

- Window 1440 × 900 by default, minimum 1060 × 680.
- Sidebar 232 px: wordmark and collapse, find field with `Ctrl K`, New thread, nine nav rows, Pinned and Recent threads, a "Stays on this device" card (model, public requests today), Activity, Settings. There is no account block.
- Top bar 48 px: title, a mono meta line, page actions on the right, then the Pilot button (`Ctrl J`) and notifications on every screen.
- Main area: one of three layouts. List plus detail panel (Claims, Watchlist, Calls). Filters plus content (Library, Settings). Conversation plus workbench (Threads, Workflow builder, Report).

## Components to build in M1

Each exists in Figma under Foundations with these names; mirror the names in `src/ui`.

| Figma component | Notes |
|---|---|
| `Button/Primary`, `Secondary`, `Ghost`, `Danger`, `Accent` | 28 px, optional leading icon |
| `Chip/Supported`, `Disputed`, `Contradicted`, `Unverified`, `Live`, `Accent` | Dot plus label, label is free text |
| `Tag/Neutral`, `Tag/Outline` | Counts and small labels |
| `Cite` | Numbered citation marker; clicking opens the evidence card |
| `Kbd` | Key hint |
| `Segment/On`, `Segment/Off` in a sunken track | Segmented control |
| `Input/Search` | 32 px |
| `Toggle/On`, `Toggle/Off`, `Checkbox/On`, `Checkbox/Off` | |
| `Brand/Mark`, `Brand/Wordmark` | Placeholder mark: ink square with three bars, the middle one highlighted |
| `Shell/Sidebar` | As above |
| `icon/*` | 86 Lucide icons; in code use `lucide-react` directly |

The source repo already has Button, IconButton, Chip, CitationChip, Panel, SegmentedControl, Dialog, EmptyState, ChartFrame, DataTable, GapCard, InterpretationBar, ReceiptList, SourceBadge and Stepper in `src/ui`. Restyle these to the tokens before adding new ones.

## Copy rules

- Sentence case everywhere, including buttons and headings. Small caps only through the `mono/meta` style.
- Plain words: "Stays on this device", "Not in what we have", "From a person, not a filing", "Asks you each time".
- Say the state and the next step. An empty or failed state names what happened and offers one action.
- Never round, abbreviate or re-format a financial figure in the interface. Show it as extracted, with its unit.
- Sample data in the designs is fictional (Halden Freight Systems, Corvane Semiconductor, Meridia Health, Kestrel Payments and others). Keep the sample workspace fictional too.

## Not designed yet

These are specified in words in the milestone files and should follow the patterns above: Activity side sheet, command palette, Statements, Filing diff and Forensics tabs of the company page, report template picker, workflow Rehearse and Review stages, source and voice settings panels, mobile widths (out of scope).
