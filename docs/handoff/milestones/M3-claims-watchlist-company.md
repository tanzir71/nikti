# M3 · Claims, watchlist, company page

**Outcome.** The verification core is visible: a ledger of claims with verdicts and cause chains, the watchlist sweep with checks per company, and a company page where any number explains itself.

**Read first.** `01-product.md` (Watchlist, Company page, Claims), `design/screens/03-claims-ledger.png`, `04-watchlist.png`, `06-company-page.png`. In the source: `checks/`, `models/` (claims store, resolution), `runtime/lineage.rs`, `runtime/surveillance.rs`, `runtime/detectors.rs`, and the unused UI in `src/features/integrity`, `reconcile`, `trace`, `findings`, `preflight`. Most of the Rust needed here exists and has no UI caller.

## Tasks

- **M3-T1 Claims commands.** `claims_list(filter)`, `claim_detail(id)`, `claim_decide(id, verdict, note)` on top of `fact_claims`, `document_claims`, `disagreements`, `check_results`, `resolution_decisions`. Verdict mapping: check passes and sources agree gives Supported; figure matches but stated cause or wording does not gives Disputed; filed figure differs beyond the review threshold gives Contradicted; no filed figure gives Unverified. Write the mapping as one pure function with table-driven tests.
- **M3-T2 Claims ledger screen.** Segmented filter with counts (Needs review, Disputed, Contradicted, Supported, All), Company and Said-in filters, table columns Claim, Company, Said in, Verdict, Gap. Row click opens the detail panel. Footer note: "Verdicts come from 14 fixed checks. A model may read text, but it never supplies a number." (use the real check count).
- **M3-T3 Claim detail as a cause chain.** Steps: The claim, What the filing shows, Caused by (when a bridge or footnote explains it), Reading (model interpretation, marked as such), Not in what we have (gap with action). Each step shows its evidence kind mark and source line and opens the evidence card. Below: Checks run with pass or mismatch. Bottom: decision buttons that write a decision with the local identity and time.
- **M3-T4 Tracked claims.** Forecast statements get verdict Unverified with label "Tracked" and a row in `claim_tracking`; when a later filing for that company arrives, re-run the check and post the result to the Desk.
- **M3-T5 Watchlist screen.** Import holdings (workbook, pasted table, manual), Run sweep, stepper with the five visible stages and their counts, holdings table (ticker, name, weight, last filing, checks bar, open flags, sanctions), blind-spots strip with an import action.
- **M3-T6 Sync without a backend.** The Sync stage now means: refresh enabled public connectors for each holding (SEC company facts, GLEIF hierarchy, sanctions lists, FX) and re-index changed local files. Companies with no machine-readable source are listed as blind spots, never silently skipped.
- **M3-T7 Findings panel.** "To review" list with severity chip, ticker, title, detector name, and "Why" opening the value trace (`trace_value`). Dismiss and note as today.
- **M3-T8 Company page: Overview.** Tabs row and context bar (period, currency, peers). Freshness strip. Four KPI tiles with sparklines from standard-model facts; a chip on a tile when a claim about that figure is open. Margin chart with filing and call events pinned (Recharts, chart or table toggle). Peers table. "Changed in this filing" list from a section-level diff of the two newest filings.
- **M3-T9 Explain a number.** New command `explain_value(fact_id)` returning read-from (document, page, raw values), calculation (formula in code), cross-check (other sources and whether they match), used-in (claims, reports). Clicking any figure on the company page, in a claim or in a thread table opens this card.
- **M3-T10 Company page: Statements and Filing diff tabs.** Statements: the standard-model table by period with restated cells flagged. Filing diff: sections added, removed, reworded between two filings, with the changed sentences side by side. Not designed in Figma; follow the table and panel patterns.
- **M3-T11 Company page: Forensics tab (first cut).** A one-sentence conclusion with counts and the priority changes as cause chains (reuse M3-T3). Copy as CSV, Markdown or JSON. Lettered schedules are out of scope.

## Milestone checks

1. In the sample workspace, at least one claim of each verdict exists and opens with a complete chain.
2. A decision on a claim appears in the audit trail with time and `local-user`.
3. A sweep over the sample watchlist finishes offline using cached public data and shows blind spots for a company with only PDFs.
4. `explain_value` works for every figure shown on the company Overview.
5. Tests for the verdict mapping, tracked-claim re-check and filing diff pass. Compare with the three screens. Push.
