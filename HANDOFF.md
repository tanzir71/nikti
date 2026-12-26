# Nikti handoff

Start here. This folder is the complete brief for building Nikti, an open-source, login-free, local-only version of the private repo `tanzir71/lameh-desktop` (a Tauri v2 evidence workbench for portfolio surveillance, claim verification and cited reports).

The name is Nikti (Bengali নিক্তি, the goldsmith's fine balance). The owner chose it on 25 Dec 2026; "Fin Desk" was the earlier working name and must not appear in the product. How it was chosen is in `docs/handoff/08-names.md`. Keep every brand string in one place (see M0, task M0-T9) so any later rename is a one-file change.

## How to pick this up (any model, any session)

1. Read `PROGRESS.md`. It says which milestone and task is current, what was decided, and what is blocked.
2. Open the milestone file named there (`docs/handoff/milestones/Mx-*.md`) and find the first unticked task.
3. Read only the handoff docs that task lists under "Read first".
4. Do the task. Run its checks. Tick it in `PROGRESS.md`, add one line to the session log, commit.
5. At the end of a milestone, run the milestone checks, push, and move the pointer in `PROGRESS.md`.

Do not ask the owner questions. Every open choice has a default in `PROGRESS.md` under "Decisions". If a task cannot proceed, write why under "Blocked" in `PROGRESS.md`, then continue with the next task that does not depend on it.

## Read order

| File | What it holds |
|---|---|
| `PROGRESS.md` | Ledger: current pointer, task checklists, decisions, blocked items, session log |
| `docs/handoff/01-product.md` | What the product is, every module and feature, what was cut |
| `docs/handoff/02-design.md` | Figma file, screen node IDs, tokens, components, copy rules, screenshot index |
| `docs/handoff/03-architecture.md` | What stays from the source repo, what goes, what is new, data model, commands |
| `docs/handoff/04-strip-list.md` | Exact steps to remove login, Lameh servers and brand before the first push |
| `docs/handoff/04b-strip-audit-full.md` | The full file-and-line audit behind the strip list |
| `docs/handoff/05-calls.md` | Listening, call copilot and the calling agent, with the consent rules |
| `docs/handoff/06-pilot.md` | The voice and screen agent, permissions and integrations |
| `docs/handoff/07-landing.md` | Landing page build for GitHub Pages |
| `docs/handoff/08-names.md` | Name candidates and clash notes |
| `docs/handoff/milestones/` | One file per milestone, M0 to M9 |
| `design/tokens.json` | Colour, type, radius and spacing tokens, light and dark |
| `design/screens/` | PNG of every designed screen, for sessions with no Figma access |
| `research/` | The research report and the raw notes it was built from |
| `scripts/verify-strip.sh`, `scripts/verify-strip.ps1` | Greps that must return nothing before any push |

## Rules that hold for every task

1. **No account.** No sign-in, no user server, no organisation. One constant local identity (`local-user`, `local`).
2. **One egress gate.** Every outbound request (public data, model endpoint, MCP server, SIP, update check) goes through the single Rust HTTP/egress layer, is checked against the allowlist the user controls, and is written to the egress log. The WebView never makes a remote request. Loopback is the default for models.
3. **No telemetry.** No analytics, crash reporting or silent update pings. Update checks are manual.
4. **Numbers never come from a model.** Models read and draft with placeholders. Rust extracts figures, computes and verifies. Keep the existing prompt rule that forbids digits.
5. **Say what is missing.** When evidence is absent, show a gap ("Not in what we have") with the next action. Never fill a gap with a guess.
6. **Fresh history.** The source repo's git history must never reach the new repo. Run `scripts/verify-strip` before every push. No `@lameh.ai` address in commits, code or User-Agent strings.
7. **Calls need a yes.** Nothing dials without the user approving that specific call. The agent always says it is automated, asks before recording, and declines non-public information. Details in `05-calls.md`.
8. **Pilot asks.** Screen reading is allowed while Pilot is on. Clicking and typing on a new site or app, and every download, needs approval. Password fields are never read or typed. Paying, trading and sending messages are never done. Details in `06-pilot.md`.
9. **Design is the Figma file.** Use `design/tokens.json` and the screens. Compact, calm, sentence case, no italics, IBM Plex bundled with the app, light and dark from the same tokens.
10. **Commit per task, push per milestone, no pull requests.** The owner opens pull requests by hand. Commit message format: `M2-T4: short description`.
11. **Keep the ledger true.** A task is ticked only when its checks pass. If you stop mid-task, say so in the session log.

## Milestones

| # | Name | Outcome |
|---|---|---|
| M0 | Fork and strip | Code copied with no history, login and Lameh servers removed, renamed, builds, tests pass, pushed to a new private repo |
| M1 | Shell and design system | Tokens, bundled fonts, light and dark, new sidebar shell, base components |
| M2 | Desk, threads, evidence | Desk home, thread with plan and tool rows, cited answer, evidence workbench, gap cards |
| M3 | Claims, watchlist, company | Claims ledger with cause chain, watchlist sweep, company page with explain-a-number |
| M4 | Library and reports | Insight-first library, watched folders, report editor with receipt and evidence bundle |
| M5 | Workflows and graph | Sentence-step workflows with fixed permissions, relationship lanes and edge review |
| M6 | Settings, network, first run | No-account first run, sources, egress allowlist and log, model and voice set-up |
| M7 | Listen and calls | Webcast listening, call copilot, then the calling agent on the user's SIP line |
| M8 | Pilot | Voice and screen agent with approvals, browser tools over MCP |
| M9 | Landing and release | GitHub Pages landing page, unsigned and signed builds, licence and notices |

M0 must finish before anything else. M1 must finish before M2 to M6. M2 to M6 can be done in any order after M1, though the listed order is the least rework. M7 and M8 depend on M6.

The research report ends with its own plan table (steps 0 to 10). It covers the same work in a different order and numbering: it puts a first public release after the core screens, because free code signing needs an already-released project. The milestones in this folder are the ones to follow. If the owner settles D2 early, the release tasks M9-T4 to M9-T9 can be done any time after M6 without changing anything else. Where the report describes the look of the Lameh Figma file (Inter, Phosphor icons, glass panels, a green accent), it is describing where ideas came from; the look to build is the Nikti file described in `docs/handoff/02-design.md`.

## Environment

- Windows is the development machine; the app targets Windows, macOS and Linux.
- Folder: `D:\claude-upgrade-26\fin-desk` (this folder; it keeps the old working name and nothing depends on that). The new git repo is initialised here in M0.
- Tools the source repo expects: Node 24.18, pnpm 10.14, Rust 1.97 (via `rust-toolchain.toml`), `just`, WebView2 runtime, Visual Studio C++ Build Tools. `just doctor` reports what is missing.
- GitHub: account `tanzir71`. New private repo name: `nikti`.

## Links

- Figma file: https://www.figma.com/design/z8lrpCHBAq2lxz0wSUeSXh
- Source repo (private, read-only reference): https://github.com/tanzir71/lameh-desktop
- Research report: `research/Open source evidence workbench plan.md` (written before the name was chosen, so it and the notes still say Fin Desk)

## One thing only the owner can settle

The source repo was written for Lameh. Whether its Rust and React code may be published under an open licence is a question for the owner and Lameh, not for an implementing agent. Until the owner says so in `PROGRESS.md` (Decision D2), keep the new repo private and do not add a public licence badge, publish releases or enable GitHub Pages.
