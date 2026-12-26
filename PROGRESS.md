# Progress ledger

Any model picking this up: read this file first, then the milestone file for the current pointer. Rules are in `HANDOFF.md`.

## Current pointer

- **Milestone:** M0 · Fork and strip
- **Next task:** M0-T12
- **Last verified commit:** none (the repo does not exist yet)
- **Source commit copied from:** `4870bdab3dcc11a320da0e28cca41eeac995080d`

## Milestone status

| # | Milestone | Status | Pushed |
|---|---|---|---|
| M0 | Fork and strip | In progress | |
| M1 | Shell and design system | Not started | |
| M2 | Desk, threads, evidence | Not started | |
| M3 | Claims, watchlist, company | Not started | |
| M4 | Library and reports | Not started | |
| M5 | Workflows and graph | Not started | |
| M6 | Settings, network, first run | Not started | |
| M7 | Listen and calls (parts A, B, C) | Not started | |
| M8 | Pilot | Not started | |
| M9 | Landing and release | Not started | |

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

- 2026-12-25 · M0-T12–T14 · Desktop controls were stopped during the export check. The sample evidence query returned cited results and PDF, DOCX and Markdown outputs. Save As opened but the export file and link launch are unconfirmed. The two-company suggestion requested clarification. The one-page memo action showed two pages. Revisit those in M2 and M4.
- 2026-12-25 · Owner instruction · Defer verification and keep testing minimal while the computer is in use. Continue with Figma implementation now. Leave verification-dependent boxes, commits and the private push pending. M0 source is preserved separately for the clean initial commit.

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
