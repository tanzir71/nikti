# M2 · Desk, threads, evidence

**Outcome.** The two screens a user lives in: the Desk home and a thread with a cited answer beside its evidence.

**Read first.** `01-product.md` (Desk, Threads), `design/screens/01-desk.png`, `02-thread-and-evidence.png`. In the source: the start screen and thread workspace moved out of `app-shell.tsx` in M1, `threads/*`, `workbench/*`, `ui/gap-card.tsx`, `follow-ups/follow-up-bar.tsx`, and the unused `features/research`, `features/evidence`, `features/trace` components.

## Tasks

- **M2-T1 Desk layout.** Composer card (placeholder, Attach, Paste table, Deep research toggle, model status, send), starter chips from the skill catalogue (five most relevant), two-column body. Keep `route_input` routing unchanged.
- **M2-T2 "Since you were last here".** New command `desk_changes_since(last_open)` that merges, newest first: documents added to the reference or private store for watchlist companies, new findings, finished runs, finished calls (empty until M7). Each row: kind icon, company and ticker, one sentence, verdict or status chip, time. Segmented filter All, Findings, Runs, Calls. Store `last_open` in app metadata. Empty state: "Nothing has changed since you were last here."
- **M2-T3 Right column.** Watchlist card (top six by most recent change, with new-item counts), Tonight card (due automations from the existing tables; calls row hidden until M7), Worth a look card (existing idea tiles with their reason and source line).
- **M2-T4 Thread header and turn layout.** User bubble right-aligned; tool summary line ("Planned 4 steps, ran 6 tools · 4 sources · 11s · on this device") that expands to the plan card and tool groups. Follow the reference rules: a lead sentence before each group, one outcome line after, one live status line per turn, groups fold when the answer starts. Use the existing `conversation-progress`, `conversation-token` and `conversation-fetch` events.
- **M2-T5 Answer block.** Verdict chip and one-line headline when the question is a claim check; grounded claims with `Cite` markers that scroll the workbench to the card; inline tables for computed bridges with mono figures; claims appear only after verification (keep ADR 0002's rule).
- **M2-T6 Gap card.** Restyle the existing GapCard to "Not in what we have" with actions. Add the action "Add to call plan" (stores an open question linked to the thread; the Calls module consumes it in M7; until then it shows under the thread's Coverage segment).
- **M2-T7 Follow-ups and composer.** Follow-up pills from `plan_follow_ups`; bottom composer with `@` company mention and attach.
- **M2-T8 Workbench.** 468 px panel, resizable 320 to 620 as today. Segments Evidence, Outputs, Coverage. Evidence legend row. Evidence card: cite number, title, location line, kind tag, quote with a left rule, PDF page thumbnail with the cited span highlighted when a page exists, fetch line (source, time, hash prefix). The card of the hovered or clicked citation gets the accent border.
- **M2-T9 Coverage segment.** Workspace files with marks (being read, cited, attached) and an "All files / This prompt" switch.
- **M2-T10 Terminal threads.** Restyle terminal blocks, pinned views and promoted sections to the new tokens. Surface the mnemonics in the command palette.
- **M2-T11 Deterministic path.** With no model configured, the same screens work: the answer block shows the deterministic composition and a quiet note "No model connected. Figures and sources only."

## Milestone checks

1. Ask a claim-check question in the sample workspace: the answer shows citations, the workbench shows matching cards, a gap card appears when evidence is missing.
2. The same question with the model endpoint stopped still returns figures and sources.
3. `just eval never-stuck` passes. `pnpm test`, `cargo test` pass.
4. Compare with `01-desk.png` and `02-thread-and-evidence.png` in both themes. Push.
