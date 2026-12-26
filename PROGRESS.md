# Progress ledger

Any model picking this up: read this file first, then the milestone file for the current pointer. Rules are in `HANDOFF.md`.

## Current pointer

- **Milestone:** M1 · Shell and design system (M0 verification deferred)
- **Next task:** M1-T1
- **Last verified commit:** none yet (milestone verification deferred)
- **Public repository:** [tanzir71/nikti](https://github.com/tanzir71/nikti) · `main` · clean root `f5fde58`
- **Website:** [Nikti on GitHub Pages](https://tanzir71.github.io/nikti/) · deploy only `site/` from `main` with the Pages workflow.
- **Source commit copied from:** `4870bdab3dcc11a320da0e28cca41eeac995080d`

## Implementation checkpoint · 2026-12-26

The pointer marks the first task awaiting checks. Source edits extend through M9. Do not repeat the fork or replace these files from the earlier M0 snapshot. The owner requested a local rebuild and launch, then a private GitHub checkpoint for all source changes. App verification remains deferred. Do not operate the desktop, run tests or make live calls or external tool connections during this hold. None of the later screen changes have been visually verified in the running app.

- The old app shown during M0 still had the inherited UI. The working tree now has the Figma shell, theme tokens, local fonts, Desk, evidence, company and workflow screens, setup and specialist views. The actual Desk displays workspace records. The full-window Storybook views under Guided UX / Start screen use fictional data. Compare DeskWithSidebar and DeskWithSidebarDark to frame 01, ReviewWithEvidence and ReviewWithEvidenceDark to 02 and 02b, ThisDevice and ThisDeviceDark to 10, and CallPlan and CallPlanDark to 12. Workbench / First run has Ready and ReadyDark for 11. ClaimsLedger and ClaimsLedgerDark show the pending claims and evidence chain in frame 03. WatchlistSweep and WatchlistSweepDark show the sweep review in frame 04. CompanyOverview and CompanyOverviewDark show the quarter chart and source links in frame 06. LibraryExplore and LibraryExploreDark use fictional records for frame 05. ReportMemo, QuarterlyCheck and GraphLanes have corresponding dark stories for frames 07–09. AgentConversation and ListeningLive show frames 13 and 14 in both themes with fictional, in-memory controls. SavedAnswers and WebcastTranscript show the archived states of the Calls and Listen screens. They make no calls or audio captures. Guided UX / Pilot has ReviewFiling and ReviewFilingDark for frame 15, with additional ReviewSearch, ReviewExcel, ReviewExcelScroll, ReviewExcelScrollAndImage and ReviewRangeImage examples. CompareFilings and CompareFilingsDark show the saved report comparison with fictional indexed pages. No story can grant a real Pilot approval.
- Once verification resumes, finish M0-T12 and M0-T13 against the isolated root snapshot. Retain the later commits and the existing private remote. Then start at M1-T1. Resolve build and migration errors first. Compare the shell and Desk at 1440 × 900 and a narrow width, then the evidence thread in both themes. Check real sample, empty and offline states. Check company source navigation and workflow rehearsal with missing or ambiguous inputs. The M0 results predate this work.
- Private builds can stage a reviewed ONNX Runtime with its notices and a digest compiled into the executable. No native package or trusted publisher manifests for OCR and speech are included. Live calling, script-driven sites, broader desktop actions and real-window compatibility checks in Pilot remain open. Settings now routes manual source requests to the connector, collection or catalogue for that source and supports cancellation. Source coverage still needs live checks, including the SAMA category pages, the configured Etimad CSV and the licensed OpenSanctions connector. Pilot supports approved static pages, saved links, table extracts, tool discovery and opt-in Playwright previews. It can classify the request with an optional on-device model or use keywords and manual filing and table plans. Only the focused panel that owns the job can grant a read or download. Pilot can open its own always-on-top window before a request. The new window does not inherit a plan, a download approval or file-picker access. The first Ctrl J hold can start local dictation. A separate opt-in setting uses the installed voice for short status phrases. Capture and playback checks remain deferred. Page views use a fixed initializer to follow a reviewed link or submit an approved single-field public search. Rust fetches the exact reviewed address through the gate. The Windows Excel path requests one-time approval to read a named range through Windows UI Automation. An optional permission on the same card allows scrolling to the range endpoints for that read. Both reads require the full range in view. It uses the existing windows crate directly. A click-through outline uses the approved cell positions while Pilot reads the range a second time. A separate one-time option asks Excel to render the selected rectangle and compares Windows OCR with accessible cell text. The value-only option takes no image. Neither option sends simulated keyboard or pointer input. Browser and Excel compatibility await live checks. The native call policy is isolated from IPC. Calls has local note-taking, capture and playback, plus SIP configuration and an optional local disclosure preview. Agent voice models use a separate pack with the agent-voice feature. The native audio queue has a separate English keyword detector for consent, requests to stop and private information. The thresholds are provisional. Reference migration 7 adds optional SIP durations. The native permission check and audit are in place for a future carrier. Carrier transport and spoken tests are pending. The agent cannot register a line or dial. The landing page still shows labelled design previews. D2 and dependency licence review remain open.

## Milestone status

| # | Milestone | Status | Pushed |
|---|---|---|---|
| M0 | Fork and strip | In progress | |
| M1 | Shell and design system | In progress | |
| M2 | Desk, threads, evidence | In progress | |
| M3 | Claims, watchlist, company | In progress | |
| M4 | Library and reports | In progress | |
| M5 | Workflows and graph | In progress | |
| M6 | Settings, network, first run | In progress | |
| M7 | Listen and calls (parts A, B, C) | In progress | |
| M8 | Pilot | In progress | |
| M9 | Landing and release | In progress | |

Status values: Not started, In progress, Done, Blocked.

## Task checklist

Tick a task only when its checks pass. Task text lives in the milestone files.

### M0
- [x] M0-T1 Clone the source outside this folder
- [x] M0-T2 Copy the allowed tree
- [x] M0-T3 Fonts
- [x] M0-T4 Fix references to deleted paths
- [x] M0-T5 Local identity and Rust deletions
- [x] M0-T6 Default to quiet
- [x] M0-T7 Database baseline
- [x] M0-T8 Front-end deletions
- [x] M0-T9 Rename and centralise brand
- [x] M0-T10 Regenerate
- [x] M0-T11 Write README, env example, licence placeholder, notices
- [ ] M0-T12 Fix the capability gap
- [ ] M0-T13 Verify
- [ ] M0-T14 First commit and push

### M1
- [ ] M1-T1 Tokens
- [ ] M1-T2 Fonts
- [ ] M1-T3 Replace styles.css literals
- [ ] M1-T4 Theme switch
- [ ] M1-T5 Primitives
- [ ] M1-T6 Split app-shell.tsx
- [ ] M1-T7 Sidebar
- [ ] M1-T8 Top bar
- [ ] M1-T9 Window
- [ ] M1-T10 Tauri upgrade (optional)

### M2
- [ ] M2-T1 Desk layout
- [ ] M2-T2 Since you were last here
- [ ] M2-T3 Right column
- [ ] M2-T4 Thread header and turn layout
- [ ] M2-T5 Answer block
- [ ] M2-T6 Gap card
- [ ] M2-T7 Follow-ups and composer
- [ ] M2-T8 Workbench
- [ ] M2-T9 Coverage segment
- [ ] M2-T10 Terminal threads
- [ ] M2-T11 Deterministic path

### M3
- [ ] M3-T1 Claims commands
- [ ] M3-T2 Claims ledger screen
- [ ] M3-T3 Claim detail as a cause chain
- [ ] M3-T4 Tracked claims
- [ ] M3-T5 Watchlist screen
- [ ] M3-T6 Sync without a backend
- [ ] M3-T7 Findings panel
- [ ] M3-T8 Company page: Overview
- [ ] M3-T9 Explain a number
- [ ] M3-T10 Company page: Statements and Filing diff
- [ ] M3-T11 Company page: Forensics (first cut)

### M4
- [ ] M4-T1 File insights
- [ ] M4-T2 Library Explore
- [ ] M4-T3 Reader
- [ ] M4-T4 Ask the library
- [ ] M4-T5 Files view
- [ ] M4-T6 Watched folders
- [ ] M4-T7 Freshness
- [ ] M4-T8 Cross-platform OCR
- [ ] M4-T9 Report screen
- [ ] M4-T10 Before you export
- [ ] M4-T11 Evidence bundle
- [ ] M4-T12 Formats and versions

### M5
- [ ] M5-T1 Workflow model
- [ ] M5-T2 Triggers
- [ ] M5-T3 Draft from a sentence
- [ ] M5-T4 Builder screen
- [ ] M5-T5 Rehearse
- [ ] M5-T6 Turn on, runs, review
- [ ] M5-T7 Start from anywhere
- [ ] M5-T8 Activity
- [ ] M5-T8b Run while the app is closed
- [ ] M5-T9 Lanes view
- [ ] M5-T10 Edge detail and review
- [ ] M5-T11 Sanctions match review
- [ ] M5-T12 Edges from documents

### M6
- [ ] M6-T1 Egress gate
- [ ] M6-T2 Allowlist model
- [ ] M6-T3 Workspace folder
- [ ] M6-T4 First run
- [ ] M6-T5 SEC contact
- [ ] M6-T6 Settings shell
- [ ] M6-T7 This device
- [ ] M6-T8 Sources
- [ ] M6-T9 Models
- [ ] M6-T10 Voice
- [ ] M6-T11 Appearance and About
- [ ] M6-T12 Offline test

### M7
- [ ] M7-T1 Voice module
- [ ] M7-T2 Measure
- [ ] M7-T3 System audio capture
- [ ] M7-T4 Listen session
- [ ] M7-T5 Live claim catch
- [ ] M7-T6 Listen screen (push: part A)
- [ ] M7-T7 Two-channel capture
- [ ] M7-T8 Copilot screen (push: part B)
- [ ] M7-T9 SIP spike
- [ ] M7-T10 Line set-up
- [ ] M7-T11 Text to speech and turn taking
- [ ] M7-T12 Call state machine
- [ ] M7-T13 Inside-information guard
- [ ] M7-T14 Plan and approval screens
- [ ] M7-T15 Live call screen
- [ ] M7-T16 After the call (push: part C)

### M8
- [ ] M8-T1 MCP client
- [ ] M8-T2 Browser path
- [ ] M8-T3 Pilot session and loop
- [ ] M8-T4 Planner
- [ ] M8-T5 Approvals
- [ ] M8-T6 Hard refusals
- [ ] M8-T7 Hand-back
- [ ] M8-T8 Desktop path on Windows
- [ ] M8-T9 Voice
- [ ] M8-T10 Panel and overlay
- [ ] M8-T11 Results land in the app
- [ ] M8-T12 External agents
- [ ] M8-T13 Workflow verb

### M9
- [ ] M9-T1 Name check before release
- [ ] M9-T2 Site
- [ ] M9-T3 Truth pass
- [ ] M9-T4 Licence and notices
- [ ] M9-T5 Builds
- [ ] M9-T6 Signing (documented, off)
- [ ] M9-T7 Update check
- [ ] M9-T8 Docs
- [ ] M9-T9 Release checklist

## Decisions

Defaults chosen during planning. An implementing agent follows them without asking. Only the owner changes a row marked "Owner".

| ID | Question | Default in force | Who decides | Status |
|---|---|---|---|---|
| D1 | Product name | Nikti. Chosen by the owner on 25 Dec 2026 after a same-day recheck (npm, crates.io and PyPI free; no product of that name found). Identifiers are in the rename map in `04-strip-list.md`. "Fin Desk" is retired | Owner | Set |
| D2 | May the code be published, and under which licence | Keep the repo private. No public licence file. Planned licence when cleared: Apache-2.0 with DCO | Owner (with Lameh) | Open |
| D3 | Bundle identifier | `com.tanziro.nikti` | Owner | Default |
| D4 | Network default | Offline until first run; then only the packs the user switches on | Planner | Set |
| D5 | Default data packs | Company filings, identifiers and sanctions, rates and macro on; Saudi pack and news volume off | Planner | Set |
| D6 | Fonts | IBM Plex Sans, Mono, Serif and Sans Arabic bundled; Liberation Sans kept for documents; Janna LT removed | Planner | Set |
| D7 | Migrations | Squash to one baseline in M0 (no installed base exists) | Planner | Set |
| D8 | Calls scope | Listen, then note-taking, then agent calls on the user's SIP account. No own-SIM bridge, no PBX, no batch calling, no voice cloning | Planner | Set |
| D9 | Pilot scope | Own in-app agent on Windows plus Playwright MCP for browsers; other agents only as user-added MCP servers; ships as Experimental | Planner | Set |
| D10 | Updates and telemetry | None. Manual update check added in M9, off by default | Planner | Set |
| D11 | Git workflow | Commit per task, push per milestone, no pull requests | Owner preference | Set |

## Blocked

- 2026-12-26 · M4-T8 and M7-T1/T2 · The optional PP-OCR runtime and licensed model packs with trusted digests are not staged. Windows keeps its native OCR path. Local import of an existing OCR or speech pack checks consistency against the supplied manifest, which is not an independent publisher signature. Settings can request the files named by a trusted local manifest after a separate native confirmation. No publisher manifest is bundled. Default voice selection needs the deferred CPU measurement.
- 2026-12-26 · M9-T1/T2/T4/T5 · The site still uses identified design previews. Captures of the built app, platform installers, the fresh registry check and release checks are outstanding. Publishing and the public licence wait for D2.

- 2026-12-26 · M7-C and M8 · Live SIP, audio and external tool interoperability remain untested. No peer, approved test call or desktop session is available for these checks. Keep agent calling and unattended desktop actions unavailable. The owner's verification hold still applies.

- 2026-12-25 · M0-T12–T14 · Desktop controls were stopped during the export check. The sample evidence query returned cited results and PDF, DOCX and Markdown outputs. Save As opened but the export file and link launch are unconfirmed. The two-company suggestion requested clarification. The one-page memo action showed two pages. Revisit those in M2 and M4.
- 2026-12-26 · M2 and M4 follow-up · Explicit two-company relationship prompts now retain both names and look for evidence of a direct link. The short PDF layout can fit small overflows without dropping content. Replay the original sample suggestions and export after the verification hold. Neither original symptom has been checked in a running build.
- 2026-12-25 · Owner instruction · Defer verification and keep testing minimal while the computer is in use. Continue with Figma implementation now. The later request for a private GitHub push supersedes the commit and push hold. Leave verification-dependent boxes open. The M0 snapshot is preserved as the first commit.

- 2026-12-25 · M0-T11 · Publication stays blocked under D2. The first-party crates `nikti` and `xtask` are intentionally unlicensed. The Rust licence check against the handoff list also rejects `target-lexicon 0.13.5` (Apache-2.0 WITH LLVM-exception) and `webpki-root-certs 1.0.12` (CDLA-Permissive-2.0). Review the GASTAT reuse page and bundled IBM Plex and Liberation Sans (OFL-1.1) before distribution.
- 2026-12-25 · M0-T11 · pnpm exceptions include CC-BY-4.0 (caniuse-lite), CC0-1.0 (mdn-data), BlueOak-1.0.0 (glob, graceful-fs, lru-cache, minimatch, minipass, path-scurry), MIT-0 (@csstools/color-helpers and @csstools/css-syntax-patches-for-csstree) and 0BSD (tslib).
- 2026-12-25 · M0-T11 · Additional Rust alternatives with an allowed choice include Unlicense (aho-corasick, byteorder, byteorder-lite, csv, csv-core, fst, memchr, same-file, termcolor, walkdir, winapi-util), LGPL-2.1-or-later (r-efi), LLVM-exception (linux-raw-sys, rustix, wasi, wasip2, wit-bindgen), CC0-1.0 or MIT-0 (dunce), MIT-0 (aws-lc-sys), 0BSD (adler2) and BSL-1.0 (ryu). All versions and complete expressions are in THIRD-PARTY-NOTICES.md.

- 2026-12-25 · M0-T8 · Resolved. All 136 UI tests passed on Windows after limiting workers and allowing more time for jsdom. All nine initial failures passed on the next run, which timed out in six other files. Under sustained CPU contention, the existing review test in reference-alias-review.test.tsx took 35 seconds. Kept the checks intact and proceeded with the independent rename.

- 2026-12-25 · M0-T5 · Resolved. Upstream test `sc1_first_catalogue_sync_exposes_counts_and_import_only_odp` expected failed requests on a fresh device, contradicting the existing idle-state test. The integration test now checks fresh and attempted states separately, preserving the blocked and import guidance assertions.

## Measurements

Record numbers here when a task asks for them (M7-T2 speech real-time factor, M7-T9 SIP sidecar size and stability, reply times).

## Session log

One line per working session: `date · model · tasks finished · anything the next session must know`.

- 2026-12-25 · planning session · handoff written, Figma designed, research done · nothing built yet
- 2026-12-25 · planning session · owner chose the name Nikti; handoff, rename map, Figma and exports updated · the local folder and the Figma file title still say fin-desk / Fin Desk
- 2026-12-25 · Codex · M0-T1 · verified the audited revision outside the workspace. M0 uses a single clean root commit at T14.
- 2026-12-25 · Codex · M0-T2 · verified the allowlisted tracked files byte for byte, excluding lockfiles and build outputs.
- 2026-12-25 · Codex · M0-T3 · The desktop crate compiles with the bundled Arabic and Liberation fonts. Pinned printpdf 0.12.5 for compatibility with lopdf 0.44.
- 2026-12-25 · Codex · M0-T4 · Trimmed the workspace, CI and task runner. pnpm install and cargo check for xtask passed.
- 2026-12-25 · Codex · M0-T5 · Moved receipts to local-user/local, removed private Rust integrations, and kept resolved workbook facts and cell citations in answers. Cargo check and the complete Rust suite passed with two build jobs on Windows.
- 2026-12-25 · Codex · M0-T6 · Offline by default, no startup fetches or starter installation, exact-host HTTPS opt-in for cloud inference. Tested startup, workspace switching, forced requests, model checks and local egress receipts.
- 2026-12-25 · Codex · M0-T7 · Squashed 57 SQL migrations into independent portfolio and reference baselines at version 1. Verified clean initialization, rollback, reopen, history protections, conflict suppression, sample data and the full Rust suite.
- 2026-12-25 · Codex · M0-T9 · Centralised the app and client names, settings, events, files and links. Generated icons from the Figma mark. Only the brand files match the name check. Kept the first 100 SEC ticker test records including AAPL to exclude an unrelated symbol matching the private-server scan. The app uses no fixture for live lookups. Doctor and the UI build passed. M0-T8 awaits a full test rerun.
- 2026-12-25 · Codex · M0-T8 · Removed account UI and sync, regenerated contracts, matched JS packages to Tauri, verified first run and the offline start screen in just dev with an isolated profile. All 136 pnpm tests and pnpm build passed.
- 2026-12-25 · Codex · M0-T10 · Regenerated both lockfiles and contracts. Two just gen-types runs produced byte-identical files. Reviewed 16 layout pages, confirmed the counts and reran the ten-document snapshot test. Generated sample data offline using only bundled Tadawul and GLEIF snapshots for name checks.
- 2026-12-25 · Codex · M0-T11 · Wrote the setup guide, optional model settings, licence placeholder and notices. Audited both Rust manifests with cargo-deny and Cargo metadata plus the installed workspace with pnpm licenses. Review items are under Blocked.
- 2026-12-25 · Codex · M0-T12 in progress · Limited main-window access to pickers, selection-scoped reads and web or email links. Initial strip audit returned zero bytes. Remaining checks deferred by owner.
- 2026-12-26 · Codex · M1-T1–T9, implementation in progress · Added token generation, local Plex families, themed controls and stories, sidebar, top bar and split shell. The window already uses the requested dimensions and state plugin. Optional upgrade deferred until checks pass.
- 2026-12-26 · Codex · M2-T1–T11, implementation in progress · Desk feed and panels, compact turns and composer, linked citations, file coverage, saved call questions, deterministic status and terminal palette. Pending checks, claim headline and live progress refinements. Owner requested source edits while the computer is in use, with verification later. Keep tasks unticked pending those checks.
- 2026-12-26 · Codex · M3-T1–T11, implementation in progress · Added the local claims ledger with independent comparisons, a separate audit record for reviews, a fictional sample briefing, forecast refresh on Desk load, watchlist import and sweep controls, cached name screening, company statements, chart, comparisons and section diff. Pending checks and additional work on source refresh, matching and missing data. No live profile used.
- 2026-12-26 · Codex · M4 in progress · Implemented the private shelf, reader, import receipts, opt-in folder monitor, filing lag estimates, report paper and outline, revision controls, export checks, cited record bundles and receipt verification. Pending checks, optional PP-OCR, model-assisted insights, fuller version grouping and coverage of all source types. No folder selected or monitor started during edits.
- 2026-12-26 · Codex · M5 in progress · Added versioned workflow drafts, local rehearsal, run records and schedule integration, builder, Activity sheet, graph lanes, network, name decisions and review queue. Pending checks, more specialised playbook and per-company execution, plan approval continuation, model-assisted slots, headless scheduler, broader public graph and manual input support. Scheduler remains off.
- 2026-12-26 · Codex · M6 in progress · Added a single HTTP request gate, local request audit, setup and device settings, folder selection at restart, SQLite backup, evidence export, model discovery after Start, public host confirmation and SEC contact preferences. No app launched and no folders, scheduled tasks or network choices activated. Pending checks, keychain sources, model dialog polish and remaining voice features.
- 2026-12-26 · Codex · M7 in progress · Call inbox, plan, disclosure, typed notes, consent, recording and listening layouts. Added a feature-gated Sherpa path, a system picker and separate microphone channel, local transcript and receipt storage. Agent calling disabled. No approvals, SIP peer, recording permission, downloads or measurements performed. Pending dependency lock, voice model distribution, native capture support, recovery, forecast follow-up, SIP/TTS, remaining safeguards and checks.
- 2026-12-26 · Codex · M8 in progress · Added the Experimental preference, floating panel, plan, workflow queue, per-address receipts, local dictation path and gated retrieval for public HTML tables and PDFs. New sites and every PDF require an explicit decision. No jobs executed. Pending checks, isolated browser and MCP transport, desktop observation and hand-back outside the app, richer planning, overlay and attached screenshot support.
- 2026-12-26 · Codex · M9 in progress · Prepared a private, self-contained landing preview, shared token generation, manual update request with confirmation, unsigned tag-to-draft workflow, README, security guidance and release checklist. Used supplied design previews until app captures are possible. Removed unsupported release, licence, install, automatic calling, full desktop control, offline and telemetry guarantees, fixed check count and key-backed feed claims from landing copy. No browser, registry review, build, tag or release run. D2, licence review, real screenshots and checks still pending. Owner only after clearance and checks: make public, enable Pages, publish release, apply for signing, announce.
- 2026-12-26 · Codex · M1–M3 follow-up · Fixed a sidebar style collision, routed Desk and Activity events to the relevant call or workflow, connected public request counts to the network log, and kept partial model output out of the thread until evidence is ready.
- 2026-12-26 · Codex · M5–M6 follow-up · Added workflow continuation and a disabled-by-default headless schedule, local credential handles and previews for fixed public feed hosts. Updated the Rust lockfile. No system jobs registered and no feeds contacted.
- 2026-12-26 · Codex · M7–M8 follow-up · Added interrupted call recovery, claim follow-up, editing of call plans, local voice model import and one-time MCP tool discovery after review. No recordings made, models downloaded or external servers started. Pending verification and the remaining capabilities listed above.
- 2026-12-26 · Codex · M2–M4 · Updated Desk title spacing and thread header actions, adjusted the Evidence panel width limit to the thread area and added keyboard resizing. Review a ledger comparison in a local thread and export verified turns with their cited records and receipt. Added bridge rows, Library page search results and highlights, shared PDF previews, explicit revision grouping and Pilot history. Attached the reference store when running due schedules.
- 2026-12-26 · Codex · M6 · Moved local model trials into the explicit Start operation so unsuccessful discovery leaves first run incomplete. Updated first-run Storybook examples and regression test sources. No builds, launches, probes or tests run. Verification remains deferred by request.
- 2026-12-26 · Codex · M1, M6 · Added native modal focus handling, model discovery by explicit action, check-before-save and a capability table from the skill registry. Added a ten-second local microphone level meter controlled by the user. No devices opened or tests run.
- 2026-12-26 · Codex · M5 · Wired the workflow builder to the cached public playbooks with an indicator, auditor or regulation field where relevant. Kept public data out of sample runs. Added company scope, per-company results and missing-company gaps for watchlist steps. Playbooks that still need extra register inputs return a gap. No workflows or schedules executed.
- 2026-12-26 · Codex · M4 · Index the saved sample PDFs by actual page, use the bytes on disk for hashes, and label the fictional sources. Added a paged read-only workbook viewer with worksheet selection and cell addresses. No sample reset, imports, launches or checks performed.
- 2026-12-26 · Codex · M1/M2 · Moved the sample marker and workspace actions into the sidebar so the banner no longer displaces page headers. Desk now uses the Figma composer and rail dimensions, Continue sits under More ways, and Plan a verification call opens an unsent plan. Visual review and checks remain deferred.
- 2026-12-26 · Codex · M2/M4 · Grouped supporting records and verification details in the expandable thread summary. Evidence gaps open the local Filings collection with a return action and a company filter when the thread identifies a single company. No app run.
- 2026-12-26 · Codex · M7-T2 · Added just measure-voice with a bundled synthetic English briefing rendered locally to memory and saved as PCM. Shares Listen’s audio block handling and reports load time, transcript and CPU real-time factor separately. No microphone or speaker use. Measurement and default Whisper selection still pending.
- 2026-12-26 · Codex · M8 · Added input timestamp checks during approved Windows transfers, cancellation while stalled on the network, explicit Resume, protected field recognition and offline test cases for untrusted approval text. No input hooks installed, transfers started, or tests run. Escape handling is still panel-local.
- 2026-12-26 · Codex · M1/M2/M4 · Added a full Desk Storybook frame using the supplied fictional companies. Updated the shell’s offline setup scenario, kept the startup listeners stable on thread changes and renamed the memo follow-up to reflect its variable length. The existing report renderer still paginates by content. Verification remains deferred.
- 2026-12-26 · Codex · M2/M3/M4 · Point sample comparisons, relationship edges and findings at separate fictional text exhibits instead of nonexistent PDF pages. Updated the pending fixture regression case for repeat loading and exact cited text. Coverage now uses Library titles and requests thumbnails only for available pages. No workspace opened, migrated or reset.
- 2026-12-26 · Codex · M0/M1/M6 · Replaced the webview opener capability with an explicit one-use native link decision behind the offline and sample restrictions. The log records the domain and outcome, excluding recipients and query strings. Settings distinguishes external handoffs from measured bytes. Consolidated the remaining card corners and display sizes under theme tokens. No browser opened or checks run.
- 2026-12-26 · Codex · M6-T7 · Group network disclosures by destination for the entire local day, including external browser and mail handoffs, even when entries have scrolled beyond the visible history. No requests, launches, or verification.
- 2026-12-26 · Codex · M1-T3 · Removed superseded onboarding, guide, thread picker, starter and catalogue rules. Retained selectors shared by the specialist data panels and attachment flows. Visual and build checks remain deferred.
- 2026-12-26 · Codex · M5-T3/T5/T6/T11 · Connected sanctions workflows to the same cached name and alias matching used in Watchlist and Graph. Store source dates, record IDs, decisions and coverage gaps with the run. Review links open Graph. Rehearsal uses only the latest snapshots. Added in-memory cases for later. No lists fetched or tests run.
- 2026-12-26 · Codex · M5-T3 · Added optional workflow suggestions for a configured local model. Extract only verbatim company names, indicator or lookup text and call questions from the description. Resolve names locally, require selection before applying and preserve hand-edited fields. Added offline regression cases for later. No model contacted or tests run.
- 2026-12-26 · Codex · M5-T3/T5/T6 · Covenant workflows now compare a selected series against an explicit decimal limit, sharing the existing skill’s arithmetic. Results show the reported figure, headroom and source. Missing, disputed, stale and ambiguous figures wait for review. Added boundary cases for later. No model, test or build run.
- 2026-12-26 · Codex · M3-T8/M4/M7 · Company tabs now count and open saved calls and documents, with transcript dates, direct Library links and a company-scoped plan. Only an indexed claim can anchor a call marker on a figure. Added same-basis prior-year comparisons using decimal arithmetic. No live data read or visual checks run.
- 2026-12-26 · Codex · M3-T8/T9 and M5 · Show the active figure explanation on entry and abbreviate known currency scales without changing the filed decimal. Register workflow commands at their defining modules. Recorded the deferred verification checkpoint and remaining scope. No app launch, build, test, commit or push.
- 2026-12-26 · Codex · M3-T5/T6 · Watchlist sync now checks opted-in folders, normalizes and deduplicates public identifiers, respects individual connector settings on historical FX requests, and counts actual network attempts per run. Restored saved source, detection and check gaps, affected holdings and export status. Last filing opens scoped SEC or GLEIF lookup and an explicit identity review. No sweep, folder scan, request, launch or test performed.
- 2026-12-26 · Codex · M5-T2/T5/T6/T8b · Connected scheduled filing checks to the approved SEC connector and confirmed watchlist identifiers. Grouped filing arrivals by accession. Scheduled and hand-run watchlist sweeps use the saved detector and check run. Rehearsals read local inputs or a matching frozen snapshot and leave live findings alone. Added source citations and retry details. No schedule started, HTTP sent, or test run.
- 2026-12-26 · Codex · M2-T2/M3-T3/T4/M4-T3 · Linked Desk alerts to the tracked claim and document. Linked public snapshots now carry the local company and arrival time and trigger forecast review during import. Added a paged, searchable Library reader that pins a cited source record, keeps the filed value and scale, and labels superseded evidence. No live workspace opened. Checks remain deferred.
- 2026-12-26 · Codex · M1/M2 · Refined Desk feed rows, severity marks and rail spacing against the supplied design. Thread progress now keeps source attempts with their message, including skipped or failed lookups. Token events supply status only. The summary distinguishes actual checks from attempts. No app launch or visual verification.
- 2026-12-26 · Codex · M4-T1 · Added optional on-import local sentence selection for headline figures, with a local-only call policy. Keep the stored deterministic result if the exact quote, source page, content hash or placeholder fails validation. Added regression cases for later. No document imported or model contacted.
- 2026-12-26 · Codex · M8-T7 · Added a Windows session-scoped double-Escape stop outside the panel. It reads only the current Escape state, never takes keyboard focus and stops on session end or panel reload. Updated the settings explanation and added press/release cases for later. No monitoring, session or desktop automation started.
- 2026-12-26 · Codex · M7-T5 and M3-T4 · Live and saved comparisons now share the exact decimal parser and EPS tolerance. Match unambiguous quarter labels, keep source grouping and scale, open the filed figure in place and register tracked claims when saving the transcript. Added offline fixtures. No audio, calls or tests run.
- 2026-12-26 · Codex · M1/M2 · Added paired light and dark review thread stories with fictional data and the real shell, composer, bridge, citations and evidence panel. Kept the source filter in the legend, restored the idle follow-up hint and shortened the displayed fetch time and hash. The fixture does not include a PDF. Rendering, actual PDF highlights and keyboard checks are pending.
- 2026-12-26 · Codex · M7-T12/T14 · Added local do-not-call controls to Settings and warnings to call plans. Normalised numbers block scheduling and invalidate pending agent approvals in one transaction. Removal requires a native confirmation and never reinstates a cancelled plan. Dialling stays off. Checks deferred.
- 2026-12-26 · Codex · M7-T12/T13/T16 · Wrote a transport-independent call policy for the locked disclosure, typed consent decisions, unrecorded path, voicemail, decline, single attempts, opt-out, takeover and elapsed-time cutoff. Shared literal answer storage with Copilot and distinguished duplicate questions. Authored offline fixtures only. No calls, test runs, live transport, model pass or approvals.
- 2026-12-26 · Codex · M7-T6/T8/T14 · Adjusted plan and live screens to frames 12–14. Moved status beside the title, corrected rail widths, added saved-call summaries and links from claims and answers to the transcript. Kept unsupported phone features disabled. Running UI review deferred.
- 2026-12-26 · Codex · M2-T6/T9, M7-T16 · Grouped pending questions by thread and checked their origin at plan save. Coverage now reopens each saved call with its transcript and answers. Added manual playback of up to 30 seconds of a saved turn, with consent and file digest checks and cancellation on blur. No playback or verification performed.
- 2026-12-26 · Codex · M8-T11 · Kept typed table structure from static HTML, flagged partial captures, and linked completed Pilot imports to Library. Added a local table reader with cell search, source address, digest and import log. No script execution, browser screenshot, site visit, or test run.
- 2026-12-26 · Codex · M1/M7 · Added full-window CallPlan, SavedAnswers and WebcastTranscript Storybook examples alongside DeskWithSidebar and ReviewWithEvidence. The stories use the production components with fictional, read-only call data. No app launch or checks.
- 2026-12-26 · Codex · M7-T3/T4/T7 · Added an opt-in Windows WASAPI loopback source for Listen with a separate confirmation, native PCM buffering, meter, pause, timeout and window cleanup. Kept picker capture for a specific window and the two-channel microphone path. The worklet stays in local bundled assets. No audio capture, OS prompt, build or test run. Windows endpoint compatibility remains unverified.
- 2026-12-26 · Codex · M7-T5/T6 · Split voice turns at Unicode sentence boundaries for live and saved checks, preserved original transcript spans and timestamps, and highlighted only the caught sentences. Added a multi-amount fixture. No changes to the verification hold.
- 2026-12-26 · Codex · M7-T13 · Added optional on-device review before a Copilot answer is saved and in the internal consented agent answer path. Digit masking, a boolean-only response, the egress gate and a final loopback-only policy apply. Fixed refusals always win. No model, line or test session started.
- 2026-12-26 · Codex · M7-T1 · Added manual voice downloads from a user-selected local manifest, a native review of each licence and address, a scoped egress grant and a model_pack log kind in reference schema 6. Settings includes progress and cancellation. Local and downloaded packs use staging, digest checks and a speech engine load before installation. Documented the manifest in docs/VOICE.md. Authored parser cases only. No pack fetched, build run or verification performed.
- 2026-12-26 · Codex · M2-T2/T3 · Include each company explicitly linked to a shared public document once on Desk. Suppress hidden and inactive records. Preserve watchlist ordering after a visit and show saved question, transcript and recording outcomes in the call rows. Added a small in-memory regression case for later. No checks run.
- 2026-12-26 · Codex · M6-T4 · Aligned the first-run radio cards and option spacing with frame 11. Model selection now shows cached capability results, waits for a choice when multiple models are installed, and binds short-context acceptance to the displayed limit. Added Storybook examples and deferred regression cases. No probes or UI launches.
- 2026-12-26 · Codex · M6-T7 · Separated Voice installation from the Settings overview. Added a workspace storage breakdown collected off the UI thread, compact backup times, the active tool-call format and the Save log icon. Mixed source groups now expose each permission separately. Added full-window ThisDevice and ThisDeviceDark examples with an in-memory network log. No disk scans, builds or story runs performed.
- 2026-12-26 · Codex · M8-T5/T10 · Added the frame 15 target highlight to a read-only list of approved static register links. Full addresses and cross-host warnings remain visible on the approval card. Bound each decision to the reviewed URL and the current database state. Added local light and dark Storybook examples and docs/PILOT.md guidance. No browser, transfers, screens or tests run.
- 2026-12-26 · Codex · M3-T6/M5-T6/T11 · Added opt-in refresh for sanctions workflows with one request batch per scheduler tick. Existing jobs and rehearsals keep local-only screening. The run saves the refresh outcome and request count per source. Expired or missing lists and refresh failures require review. Watchlist and Graph label stale evidence using the same age as the connectors. Authored offline cases, no checks or live requests run.
- 2026-12-26 · Codex · M4-T8 · Added optional PP-OCR source, pack import and approved downloads, Windows engine selection, and Library retry for unreadable local PDFs. Preserve existing searchable evidence and recheck the content hash before indexing. Documented pack requirements and limitations in docs/OCR.md. Added regression cases for confidence, regions and retry safeguards. No runtime, manifest or models installed. Dependency resolution, lockfile refresh and all checks deferred.
- 2026-12-26 · Codex · M4-T2/T7 and M5-T7 · Split shared public data into Macro and reference, grouped companies by ID, added due and late prompts for missing periods and saved filters scoped to the active workspace. A saved filter opens a prefilled workflow draft. Added LibraryExplore and LibraryExploreDark Storybook examples for frame 05. No story rendering, tests or other verification run.
- 2026-12-26 · Codex · M3-T5/T6 and M4-T5 · Watchlist shows new findings separately from open reviews, same-day sweep time, a title menu for workflow creation and a company selector for PDF imports. Only an explicit company import can link unassigned copies. Duplicate filings linked elsewhere are left alone. Added a regression case and full-window WatchlistSweep stories for later. No verification run.
- 2026-12-26 · Codex · M3-T6 · Made Sync open its saved sweep results, including affected holdings, cached and refreshed source counts, historical FX windows and reasons for gaps. Identity review reopens the specific SEC or GLEIF code used by that sweep. Added a deferred regression case. No sources contacted or checks run.
- 2026-12-26 · Codex · M8-T1/T2/T5/T11 · Added explicit Playwright preview permissions, per-read approval and a fixed isolated renderer for public extracts. Only snapshot and screenshot tools are permitted. Store the source and image hashes, save the static preview in the panel and Library and record the provider approval. Provider compatibility and cancellation still need a live check. No browser, server, request or test started.
- 2026-12-26 · Codex · M8-T2/T3/T4/T5/T6/T11 · Added reviewed public page links, Back over saved results, retry reasons and an optional Playwright page view. One approved browser action can release one matching gated GET, including a reviewed single-field register search. Added source fixtures and a search approval story. Updated the Pilot guide. No browser, builds or checks run.
- 2026-12-26 · Codex · M1-T7 / M3-T1–T3 · Sidebar counts assessments awaiting a decision on the current evidence. Claims shows measure, scale, period and source kind, plus the supporting wording on expansion. Moved thread review into the detail header. Added ClaimsLedger in both themes. Checks deferred.
- 2026-12-26 · Codex · M3-T8–T10 · Separated fiscal quarter and annual history, preserved ambiguous source rows in Statements, linked chart and explanation details to evidence and added a comparable peer column when data permits. Authored series fixtures and CompanyOverview in both themes. No checks run.
- 2026-12-26 · Codex · M4-T9/T10/T12 · Linked report citations and sources on focus and pointer hover. Stabilised outline navigation at the page end and made incomplete export checks visible. Added ReportMemo in both themes. Verification deferred.
- 2026-12-26 · Codex · M5-T4/T9/T10/T11 · Matched the workflow assumptions, step selection and side panels to frame 08. Added one local sanctions lookup for the center and its direct subsidiaries, with per-entity questions and highlighted differences. Added QuarterlyCheck and GraphLanes fixtures in both themes. No tests or builds run.
- 2026-12-26 · Codex · M7-T4/T6/T8/T15 · Separated the transcript and evidence display from capture and playback. Added speaker jumps, a numeric filter and per-question answers. AgentConversation and ListeningLive use in-memory actions and fictional turns only. No SIP connection, audio, builds or verification.
- 2026-12-26 · Codex · M1-T3/T4 / M6-T4 / M7-T14 · Restricted global SVG sizing to Lucide icons so charts and illustrations keep their own dimensions. Added dark examples for Desk, setup and the call plan. Checks deferred.
- 2026-12-26 · Codex · M8-T3/T5/T10 · Added literal filing dates and sizes for unambiguous links in simple register tables. The preview shows the source address and marks different hosts. Kept per-file approval, the exact address, Back, stop controls and a persistent active-session indicator. Documented the 15 frame examples. Checks deferred.
- 2026-12-26 · Codex · M8-T3/T4/T5/T6/T7/T8/T11 · Added an optional Windows Excel range plan with one-time approval, app and elevation checks, repeated reads on a dedicated UI Automation thread, hand-back and local Library tables with row and column labels. The read-only path uses windows directly and requires an exact visible grid. Added local Storybook examples and deferred regression cases. No Excel instance, desktop windows, screenshots or clipboard were accessed. No builds or tests run.
- 2026-12-26 · Codex · M7-T10 · Added SIP line setup for an existing carrier in Settings and the Network allowlist. Host permission defaults off. Credentials use the operating system keychain, the local reference uses a random handle, and saving, allowing and removing require native confirmation. No credentials were provided, no keychain operations ran and no registration or test call is available. Checks deferred.
- 2026-12-26 · Codex · M7-T11 · Added optional agent-voice pack support, Kokoro 16 kHz synthesis and Smart Turn v3 inference. Both use the existing reviewed installer. Shared packaged ONNX Runtime initialisation with OCR. Settings separates recognition from speaking. Dependency resolution, lockfile update, model packaging, synthesis, measurements and checks remain deferred.
- 2026-12-26 · Codex · M7-T11/T12/T14 · Bound fixed audio to the approved plan hash before the first attempt. Added a 20 ms playback queue, pause on remote speech, turn detection, and a separate local disclosure preview for saved plans with a callback number. Added deferred cases for an interrupted disclosure and changed plan. Updated the model guide and status. No synthesis, calls, downloads, desktop interaction, builds or tests performed.
- 2026-12-26 · Codex · M7-T2/T15/T16 · Preserved the remote audio end timestamp through recognition and screening. Added post-consent agent transcript lines on delivery, per-reply time measurements, and the latest completed agent call’s timing in the Line panel. Only measured replies are shown. Added deferred cases for recorded and unrecorded speech. No live call data or measurements were collected.
- 2026-12-26 · Codex · M7-T11/T12/T13 · Added the optional English keyword pack, native control routing before transcription, recording withdrawal and unrecorded decline handling. Prepared scripts outside the database lock. Added regression cases for later. No models were loaded, tests run, devices opened or calls placed.
- 2026-12-26 · Codex · M6-T8 · Replaced the generic source prompt with connector-specific fields, explicit collection and catalogue requests and failure reporting. Added a manual statistics listing refresh for the 14 registered SAMA category pages and corrected the latest-success time across stores. Added cases for source routing, dates and partial failures. No tests, builds, downloads or live requests.
- 2026-12-26 · Codex · M6-T8 · Added Stop refresh to the source dialog. Scoped cancellation to the initiating request and separated interrupted refreshes from unreachable providers. Added a deferred native cancellation case. No source traffic or tests.
- 2026-12-26 · Codex · M6-T7 / M7-T10/T12 · Bound the prepared native call to the saved SIP line. Added offline, workspace and host checks and a duration field for registration and call history. Stored no call content in the network log. Added migration and policy cases for later. No migration executed, no keychain interaction, registration, test or call.
- 2026-12-26 · Codex · M2-T5/T8 · M3-T3/T7/T9 · Preserved a second conflicting filing and its independent citation in Claims and thread reviews, with a follow-up for the call plan. Connected exact figures, quoted statements and Watchlist evidence to source details, scoped to the saved citation, with a return path from the Library. Added native and UI regression cases for later. No tests, builds or desktop interaction.
- 2026-12-26 · Codex · M2-T1/T5/T7 · Wired Desk → Verify a claim to a searchable list of local claims. Selecting a saved version opens a cited review, with a manual prompt path for a new claim. Kept filed company and period metadata for the existing follow-up planner, excluded same-period conflicts and mismatched units from change suggestions, and scoped Used by links to each saved observation. Added deferred cases for a changed claim, an empty workspace and a reopened review. No build, tests, app launch or live requests.
- 2026-12-26 · Codex · M2-T2 · M3-T5/T7 · Desk findings carry the saved run and finding IDs into the Watchlist. Current alerts open Why with the exact evidence. Older alerts show a labelled read-only sweep with a link back to current findings. Holding flag tags filter the review panel by company. Added deferred cases for current, missing and historical findings. No builds, tests, desktop activity or live requests.
- 2026-12-26 · Codex · M8-T9 · A tap opens Pilot and an initial Ctrl J hold waits 350 ms for dictation. Releasing either key ends capture and blur cancels it. Added an opt-in fixed-phrase voice using Kokoro, with session mute, focus and phase checks, and a silent fallback during calls. Updated the Pilot guide and added native and mocked audio cases for later. No models loaded, hardware used, audio played, builds or tests run.
- 2026-12-26 · Codex · M4-T8 · M7-T11 · M9-T5 · Added an opt-in local installer path for the CPU library, licence and notices. Pinned the staged library digest for the shared OCR and turn detector loader. Added packaging and tamper cases for later. No runtime supplied, checks run or release changes made to the default workflow.
- 2026-12-26 · Codex · M8-T8/T11 · Bound the optional Excel range image to its own approval target. Added a clipped Win32 rendering path, Windows OCR comparison, image hash, activity log, Pilot and Library previews, fictional stories and deferred cases. Uses PrintWindow with a range-sized bitmap instead of a full-window capture. No desktop, OCR or test sessions started.
- 2026-12-26 · Codex · M2-T4/T8/T9 · Split verified citations from sources retained after rejected claims. Coverage and the turn summary use the verified set, and expanded cards link to the original answer numbers. Added a deferred case for a rejected source later cited in the same thread. No builds, tests or desktop interaction.
- 2026-12-26 · Codex · M8-T4/T6 · Added manual selection for unclear public requests and an optional loopback-only planner with fixed output choices. Kept site and file decisions separate. Excel requests lead to the range form. Added deferred policy, schema and panel cases. No model, network, desktop or test session started.
- 2026-12-26 · Codex · M4-T9/T12 · Added a single-page fit for brief memo, brief integrity review and portfolio one-pager PDFs, including footnote space and links. Long documents retain normal pagination. Added cases for small overflows, source links, page breaks and large inputs. No export or tests run.
- 2026-12-26 · Codex · M2-T1/T5/T11 · Added named-pair handling for relationship prompts and matched-period comparisons. Scope relationship evidence to both endpoints and exclude unconfirmed model links. Keep exact amounts, periods and citations together in offline answers. Corrected numeric placeholder ordering and accounting signs. Added deferred prompt, relationship, unit, conflict and amount cases. No builds, tests or desktop activity.
- 2026-12-26 · Codex · M2-T1/T5/T11 · Shared exact company and alias selection with the thread context. Restricted named relationship evidence before limiting the rows. Saved missing evidence as a gap so local and sample answers offer call plans and filing search even without a fetch report. Kept source actions and partial failures distinct. Added deferred cases for an unrelated issuer and for restoring a gap with receipts. No verification or desktop interaction.
- 2026-12-26 · Codex · M2-T4/T6 · Grouped live and completed source checks in the thread summary. Label checks without a result separately from skipped or failed ones, exclude calculations from the source count, and use the gap state when there is nothing to verify. Added deferred source check cases. No tests, builds or desktop actions.
- 2026-12-26 · Codex · M2-T7 / M4 · Shared company picker across Desk, threads and report fields. Anchored Desk matches below the composer, added keyboard selection and dismissal, and kept mention chips tied to draft text. Included saved tickers and Arabic names in local lookup. Numeric tickers require @ in questions. Added keyboard and lookup fixtures for later. No builds, app launch or verification.
- 2026-12-26 · Codex · M8-T4/T10/T11 and M3 Filing diff · Added the final comparison step in frame 15 for requests that explicitly ask to compare a retrieved PDF. Choose an earlier visible PDF from the Library, compare indexed text on matching pages with links to both originals, and revisit recent jobs without another transfer. Bound comparisons to the approved source and file hashes. Added a step record and skipped-page notices. Kept decimal figures together in the shared text comparison, added light and dark examples, guide and deferred fixtures. No commands to launch the app, run checks or use the desktop.
- 2026-12-26 · Codex · M3-T8/T10 · Excluded non-filing records from the company comparison and used period order for the two newest filings. Kept named sections, separated generic PDF/OCR labels by page, linked both sides to the reader and listed unreadable pages separately. Added a deferred extraction fixture and CompanyFilingDiff in both themes. No verification.
- 2026-12-26 · Codex · M8-T11 / M2-T5/T8 · Added cited review threads for individual saved HTML and Excel rows. Rebuild the selected row from the stored cells, bind it to the indexed text and hash, and flag partial captures. The evidence card opens the original row and shows any existing browser or range image locally. Reused the claims review transaction. Added guide and deferred fixtures. No checks, desktop sessions or requests.
- 2026-12-26 · Codex · M8-T8/T10 · Added a temporary click-through Windows outline and Pilot label for a one-time visible Excel read. Geometry stays inside the client area and uses the selected theme. Values-only reads still work without marker support. Added deferred cases for cell interiors and monitor edges. No desktop activity or live checks.
- 2026-12-26 · Codex · M2-T1–T3 · Desk distinguishes local loading, failed snapshots and first visits. Reserved the Figma feed and card space until data arrives, added retry actions, and cleared cached counts during workspace resets. Added DeskLoading, DeskUnavailable and DeskNoChanges examples plus deferred cases. No app activity or tests.
- 2026-12-26 · Codex · M1-T7 / M2-T10 · Replaced the inherited Ctrl K overlay with a native modal and searchable action, command, skill and thread groups. Shared the New thread entry point across the sidebar, palette and shortcut. Arrow keys select a result and Enter opens it. Added cases for later. No commands executed from the palette.
- 2026-12-26 · Codex · M1-T7/T9 · Shared the responsive sidebar between the app and the full-window examples. A narrow window starts with icons, a temporary expansion preserves the saved wide setting, and the Desk tools wrap based on available space. Added a deferred layout case. No window changes or checks.
- 2026-12-26 · Codex · M1-T5/T7 · Shared the Figma mark and wordmark across setup, sidebar and Pilot. Added a reusable segment, retained primary action colors on hover, and added the three-row Foundations example, individual source components and explicit dark stories. Kept verification deferred.
- 2026-12-26 · Codex · M1-T5 / M2-T6/T7 · Unified gap and follow-up actions. Disabled connectors open a local review of the hosts and request fields, with an explicit per-source switch. Existing offline settings and historical receipts stay intact. Added sample and SEC contact handling and examples for later checks. No live requests or tests.
- 2026-12-26 · Codex · M2-T6/T7 · Clarification no longer silently chooses the first candidate. Added editable company, metric and period fields for an empty context, a draft preview, source and identifier labels, and a separate composer per selected thread. Added light and dark examples plus deferred cases. No verification run.
- 2026-12-26 · Codex · M2-T7 · Kept unsent thread drafts, company mentions, table paste choices, research state and attachments separate in memory while switching between threads. The editor reuses the Figma toggle and resizes for restored or prefilled questions. Drafts leave memory when the thread workspace unmounts. Added deferred cases without launching the app.
- 2026-12-26 · Codex · M8-T5/T7/T10 · Added a separate 396 px Pilot window positioned within the current display work area and excluded from saved workspace geometry. Added focused-window job ownership, native closure handling, local navigation back to the Library and a dedicated event and drag capability. The window starts with a blank request. Added deferred placement and owner cases. No app, desktop or tests started.
- 2026-12-26 · Codex · M8-T8 · Added an opt-in scroll action scoped to the approved Excel range and single read. UI Automation checks the grid and cell identity before moving, logs requests and still requires two matching visible reads. Added approval and endpoint cases plus panel stories for later. No Excel session or checks run.
- 2026-12-26 · Codex · M2-T2/T3 · The Desk watchlist shares a flexible ticker column so the sample suffixes stay readable. The change list now puts findings ahead of batch imports only when times match and names the sample sweep. Added a deferred ordering case. No live UI or checks.
- 2026-12-26 · Codex · M1-T5/T8 · Moved workspace messages below the thread top bar. Bounded the notice area, let long provider and storage messages wrap, and switched to shared button and icon controls. Kept the Desk and thread notices in the same slot below each title. No checks run.
- 2026-12-26 · Codex · M2-T8 / M3-T3/T9 / M4-T3/T4 · Preserved the selected page, source text, raw figure and source coordinates through the thread, Claims and Explain links into the Library. The reader keeps individual passages on a shared page, separate from the file insight. PDF highlights use source coordinates or unique text runs and leave page-only references unmarked. Added deferred cases for mixed page links, repeated amounts and wrapped excerpts. No tests or app launch.
- 2026-12-26 · Codex · M2-T5/T8 · Clicking a citation now keeps its source card compact and highlighted. The heading opens the full detail and the thumbnail links to the cited page. Kept the workbench controls and resize handle fixed when scrolling. Shared concurrent local PDF reads only within one panel, releasing workers once rendered. Both review stories now start on Note 4 with a fictional PDF that exercises the real thumbnail path. Added deferred interaction and loading cases. No UI session or tests.
- 2026-12-26 · Codex · M4-T3 / M8-T11 · A new Library request now takes effect even if the prior filing or another page of the same document is still open. A shelf refresh keeps the current selection and filters. Verification remains deferred.
- 2026-12-26 · Codex · M7-T16 · Added native confirmation for removing a saved call or unapproved plan. Removed data leaves the audit marker and do-not-call restrictions intact. An interrupted file cleanup can be retried from Calls. Only the original transcript and recording in that workspace qualify. Reopen questions that lose their final source, remove transcript search entries and keep deleted plans out of Activity and workflow completion. Added deferred database and file cases. No tests, live calls or user file operations.
- 2026-12-26 · Codex · M7-T14 · Added a user-selected destination clock to the call plan, with a local date and time preview for reminders. The zone is optional and has no authority over approval or dialing. Gave the editor labelled fields, a separate question list with origins and answer types, and a visible edit action. Included deferred cases for time changes and invalid dates. No tests or device interaction.
- 2026-12-26 · Codex · M1-T7 · Find anything now uses the same page names and icons as the sidebar and finds Watchlist companies by name or ticker. It uses the current workspace snapshot without starting a search request. Added deferred keyboard cases for ticker matches and distinguishing Reports from REPORT. No tests run.
- 2026-12-26 · Codex · M1-T7 / M6-T6 / M7-T10 · Ctrl K now opens named Settings tabs and distinguishes the Sources command from Settings Sources. Line and voice controls in Calls lead directly to their tabs. Pilot uses the same navigation state so its request survives opening Settings. No line registration, outgoing requests or testing.
- 2026-12-26 · Codex · M8-T3/T4/T10 · Pilot can display a local annual report suggestion using the register’s explicit dates or a requested title year. Generic PDF links can inherit their own row’s document and issuer. Conflicting dates, ties, mixed series and partial lists keep manual selection. Added local link filtering in both panel widths and aligned the isolated preview marker by address. Selection and download approval remain separate. Added FindAnnualReport stories and deferred extraction, filtering and approval cases. No tests, tools launched or network access.
- 2026-12-26 · Codex · M8-T3/T5/T11 · Pilot now commits the Library entry, source link, final step, receipt consumption and session result together. The underlying PDF indexing and blob storage still occur before that transaction. A duplicate PDF must match the saved bytes and retains its original title. Saved tables use a new file and discard it on a failed commit. Restart closes abandoned sessions and consumes old approvals. The reader now shows approval steps and individual page hashes. Added deferred rollback, duplicate and restart cases. No verification or live session.
- 2026-12-26 · Codex · M8-T11 / M4-T1 · Extended the transaction to PDF search indexing too. A new PDF’s chunks, vectors, Library row and Pilot source history commit together. The PDF importer handles newly written blobs on rollback. Optional OCR can still follow the initial save. Added an unrun history-failure case. No build or tests.
- 2026-12-26 · Codex · M1-T4 · Replaced the inherited dark-only window hint and restored the stored theme before mounting either desktop window. The light default, explicit dark mode and changes to the system preference share one theme function. Added deferred theme cases. No build, app launch or tests.
- 2026-12-26 · Codex · M6-T4 · Read the primary workspace’s setup flag with a local command before mounting Desk, its keyboard shortcuts or quick checks. The sample workspace leaves primary setup pending. Returning to the primary workspace re-reads the flag even if another folder previously finished setup. Reopened Settings can cancel or retry if local settings fail. Updated the setup-version expectation for M6 and added deferred workspace and dialog cases. No checks run.
- 2026-12-26 · Codex · M1-T6/T7 · Split local startup out of the shell. Thread errors now leave the health, index and model reads independent. Each live subscription is released separately on a workspace change, and older snapshots cannot overwrite a newer event. Added a deferred sidebar assertion. No tests or UI interaction.
- 2026-12-26 · Codex · M1 / M6 · Owner requested a local UI rebuild and launch only. Resolved the Settings name conflict, enabled fallible SQLite integer conversions and Windows OLE, fixed retrieval of check reasons, chart access, explanation text and streaming file digests. Bundled the UI with Vite and built nikti.exe in the debug profile with tauri/custom-protocol. The new app opened a Nikti window. Local databases and WAL files were copied to %LOCALAPPDATA%\Nikti\Backups\before-ui-update-20261226-131644 before launch. Build warnings remain. No tests, screenshots, UI interaction or milestone checks.
- 2026-12-26 · Codex · M0-T14 · Created the private tanzir71/nikti repository and initialized independent main history from the saved M0 tree (f5fde58). Grouped later work by handover task for the requested private checkpoint. The owner requested all current work in one push. Skip CI for this checkpoint and keep the milestone checks pending.
- 2026-12-26 · Codex · M1-T1/T2 · Normalized the hex case of the dark accent, first chart color and an Arabic Unicode range after the strip scan matched those literals. Regenerated the stylesheet from the design tokens. No change to the rendered values or to the strip checks.
- 2026-12-26 · Codex · M9-T2 · The owner reported that the repository is now public. GitHub confirmed public visibility and Pages already enabled on main at the repository root. That served the desktop HTML and an uncompiled TSX entry point. Added a workflow to publish only site/, relative Nikti icons for the landing and licence pages, and a favicon for the desktop HTML. Kept the design preview labels and pending licence. No visibility change, release or signing.
