# 01 · Product

## What it is

Nikti is a desktop workbench for independent analysts and small funds. It watches a list of companies, sets every claim a company makes beside the filed figure, and assembles reports in which each number opens its source page. It runs on the user's computer with no account. Public data is fetched only from sources the user switches on.

Two additions go beyond the source repo:

- **Calls.** The app can listen to a webcast, take notes on a call the user makes, or place a call itself on the user's own phone line to ask the questions the filings leave open.
- **Pilot.** A voice and screen agent in the style of OpenAI's Skydive, built from open parts, that can fetch a filing from a website or operate a desktop app under explicit approvals.

## Who it is for

One person on one machine. There are no teams, roles, share links or organisation settings. Anything in the reference designs that needs a second person becomes an export or a local list (see "Cut or adapted").

## Principles

1. **Evidence first.** Every statement in an answer or report carries a citation to a page, a filed fact or a recorded moment. Four evidence kinds are always distinguished: filed figure, company statement, model reading, not in what we have.
2. **Deterministic core.** 14 fixed checks, extraction, arithmetic and verdicts run in Rust. The app is useful with no model at all (25 of the 60 existing skills already are).
3. **Local by construction.** One workspace folder holds the database, documents, recordings and reports. One egress gate, one visible log.
4. **Calm interface.** Compact controls with room around them, sentence case, no decoration, colour only for state.
5. **Ask before acting outside the app.** Calls, downloads, clicks on a new site and anything that changes a file need a yes.

## Modules

Navigation order in the sidebar: Desk, Threads, Watchlist, Claims, Library, Reports, Workflows, Calls, Graph. Activity and Settings sit at the bottom. Pilot is a global control (button in the top bar, `Ctrl J`).

Each feature below is tagged: **[keep]** exists in the source and stays, **[surface]** exists in Rust but has no live UI today, **[new]** must be built, **[figma]** idea taken from the Lameh Light Mode file.

### Desk (home)

- **[keep]** Composer that accepts a question, a pasted table, a PDF or XLSX, or a terminal command; routes through `route_input`.
- **[keep]** Starter chips for skills; Deep research toggle; model status.
- **[new]** "Since you were last here": one list of changes since last open (new filings, findings, finished runs, finished calls), filterable by kind.
- **[keep]** "Worth a look" idea tiles with a stated reason (GDELT and Wikimedia signals, local screens).
- **[new]** "Tonight": scheduled runs and calls waiting for approval.
- **[figma]** Freshness per company (current, expected, due, late) shown on the watchlist card.

### Threads

- **[keep]** Thread kinds: surveillance, terminal, view, review. Pinned and recent lists.
- **[keep]** Grounded claims with citation chips, verified against evidence cards before display.
- **[figma]** Plan card and tool groups: a lead sentence before each group, a one-line outcome after it, one live status line, groups fold under "how this was answered" when the answer starts.
- **[keep]** Gap cards with next actions. **[new]** "Add to call plan" as a gap action.
- **[keep]** Follow-up bar with ranked next steps.
- **[keep]** Workbench with Evidence, Outputs and Coverage segments; PDF page preview with the cited span marked.
- **[figma]** Evidence legend (filed figure, company statement, model reading, not in what we have) on every evidence list.
- **[keep]** Terminal blocks: DATASET, DES, FA, CP, VS, CYCLE, CONC, COVERAGE, REPORT, DOC, CHECK, RECON, SOURCES, TRACE, FRESH, DIFF, WHY, VERIFY with pipes.
- **[figma]** Workspace file marks (being read, cited, attached) and a "this prompt" filter in the Coverage segment.

### Watchlist

- **[keep]** Import holdings from a workbook, pasted table or manual entry.
- **[keep]** Sweep with the run stages (shown as Preflight, Sync, Detect, Review, Export; the full 11-step run DAG stays underneath).
- **[surface]** Checks bar per company from `run_check_suite` and `list_check_results` (14 checks).
- **[keep]** Findings to review with severity, detector name, dismiss and notes. **[surface]** "Why" opens the value trace.
- **[keep]** Blind spots from preflight, with an import action.
- **[keep]** Sanctions screening against OFAC and UN lists.
- **[new]** Sync replaces the private backend with public connectors and local imports only.

### Company page

- **[new]** Tabs: Overview, Statements, Filing diff, Forensics, Claims, Calls, Documents.
- **[figma]** Context bar (period, currency, peers) shared by every tile.
- **[figma]** KPI tiles with sparklines; a tile shows a chip when a claim on that figure is open.
- **[figma]** Chart with filing and call events pinned on the line; chart or table toggle on every chart.
- **[figma]** Explain a number: read from, calculated, cross-checked, used in.
- **[surface]** Peers table from the standard-model facts.
- **[figma]** "Changed in this filing": section-level diff of the newest filing against the previous one.
- **[figma]** Forensics tab: restatement review with lettered schedules, a one-sentence conclusion, cause chains labelled by evidence kind, copy as CSV, Markdown or JSON. Scope this for M3 as the cause-chain view only; the full schedules are a later extension.

### Claims

- **[surface]** Claims ledger from `fact_claims`, `document_claims`, `disagreements`, `check_results`.
- **[new]** Verdicts: Supported, Disputed, Contradicted, Unverified. Unverified includes statements "from a person" captured on calls.
- **[figma]** Detail panel as a cause chain: the claim, what the filing shows, caused by, reading, not in what we have.
- **[surface]** Decision buttons write to `resolution_decisions` with the local identity and time.
- **[new]** Forecast claims are "tracked" and re-checked when the next filing arrives.

### Library

- **[keep]** Import PDF, XLSX, DOCX, CSV; local index with FTS5 and vectors; OCR spans.
- **[figma]** Explore view: one figure and one sentence per file, generated once on import, tied to a page; dropped if the figure is not on the cited page.
- **[figma]** Groups by company with a one-line summary, counts, "new" marker.
- **[figma]** Ask the library from the search field; say so when the figure is not in the library.
- **[new]** Watch a folder: files dropped there are imported in the background (replaces email-in and upload links).
- **[figma]** Duplicate detection by fingerprint, version stacking, receipt of what an import changed.
- **[keep]** Sources view: public source toggles, offline switch, packs, egress log. Moves to Settings in M6; a Sources segment stays in Library as a shortcut.

### Reports

- **[keep]** 12 templates (integrity review, investment memo, credit memo, IC paper, company brief, portfolio one-pager, surveillance report, red-flag checklist, check report, market brief, board deck, data appendix), depths, formats, languages.
- **[keep]** Outline with ready, partial and stub nodes and unlock actions.
- **[keep]** Versions, paragraph diff, refine, re-render; PDF, DOCX, XLSX, PPTX output.
- **[keep]** Receipt: SHA-256 binding of file to sources; VERIFY re-checks it.
- **[new]** "Before you export" panel: figures traced, statements from a person, model-written numbers (always zero).
- **[new]** Evidence bundle: the output, its sources and the run log in one folder or zip. This replaces sharing.

### Workflows

- **[keep]** Automations engine (60-second tick; scheduled surveillance; watchlist monitor), skill recipes, 13 playbooks.
- **[figma]** Builder with four stages: Describe, Check, Rehearse, Review. A typed job becomes sentence steps with editable values and "Assumed" markers.
- **[figma]** Verbs with fixed permissions: Read, Compare, Calculate, Draft run alone; Test stops when unsure; Call and Ask need approval each time; Tell posts to the Desk. Trades and payments are never a step.
- **[figma]** Triggers: by hand, on a date, when a file arrives in a watched folder, when a company files, when a figure changes.
- **[figma]** Rehearse on a past quarter before turning on; the old version keeps running until the new one is accepted.
- **[new]** Call step: plans a call from the open questions of a run.

### Calls

See `05-calls.md`. In short: Listen (system audio, no line), Take notes on my call, and Agent call on the user's SIP account. Call list, plan with questions and rules, approval, live transcript, captured answers as claims marked "from a person".

### Graph

- **[keep]** Entity graph (petgraph), GLEIF parent and child hierarchy, entity resolution, alias decisions.
- **[figma]** Lanes around one company (owned by, owns, where its directors also sit) with a Lanes or Network toggle.
- **[surface]** Edge review queue for model-read relationships (`list_model_edge_reviews`, `review_model_edge`).
- **[new]** Sanctions name-match review with a side-by-side comparison and a decision.
- **[new]** Relationship edges now come only from public registers and the user's documents (the private adapters are removed).

### Pilot

See `06-pilot.md`. A floating panel with what was said, the plan, an approval card, and the permission table.

### Activity

- **[figma]** Ongoing processes: needs you, running, failed, done. Reads the local job queue (document jobs, sweeps, imports, calls, workflow runs).

### Settings

- **[new]** This device: workspace folder, backup, export everything.
- **[keep]** Models: endpoint probe for context length, JSON schema, tool-call shape. Local or private-network addresses only by default.
- **[new]** Voice: speech-to-text, turn taking and speaking voice, all on device.
- **[keep]** Sources: per-source toggle. **[new]** Free keys the user supplies are stored in the OS keychain.
- **[new]** Network: offline switch, allowlist, egress log for every kind of request.
- **[new]** Pilot and Calls permissions.
- **[new]** Appearance: light, dark, system.
- **[new]** First run with no account: folder, model, sources, sample workspace.

## Cut or adapted from the references

| Reference idea | Decision |
|---|---|
| Sign-in, account block, organisation, roles | Cut |
| Share sheet, link reach, approvals | Evidence bundle export |
| Stakeholder request links and reminders | Open-questions list feeding a call plan or a drafted email the user sends |
| Who-can-see columns, sender tabs | Cut; keep a "source" facet (upload, watched folder, call, Pilot, workflow) |
| Email-in for documents | Watched folder |
| Library "verified" mark by colleagues | "Checked by me on" date |
| Excel add-in | Workbook export with formulas |
| Tools offered to other assistants | Optional local MCP server (after M8, not in scope for the first release) |
| Live prices | Imported file or a free-key source the user adds |
| Lameh View Analysis, account documents, Tadawul disclosures, tenders, bankruptcy, board analysis feeds | Cut with the private backend; replaced by SEC XBRL facts, local statement import and the user's documents |

## Data that ships

| Pack | Default | Contents |
|---|---|---|
| Company filings | On | SEC EDGAR tickers and XBRL company facts |
| Identifiers and sanctions | On | GLEIF, OFAC SDN, UN consolidated list, Wikidata |
| Rates and macro | On | ECB reference rates, IMF DataMapper, World Bank |
| Saudi open data | Off | The existing bundled starter pack and the Saudi connectors |
| News volume | Off | GDELT and Wikimedia page views (sends company names as search terms) |
| Free-key sources | Off | FRED, UK Companies House, EDINET, Alpha Vantage; added only when the user supplies a key |

Sources whose terms forbid automated collection (SEDAR+, HKEX, ASX, Google News) are not added. OpenSanctions stays disabled because its data licence is non-commercial.

## Glossary

- **Claim**: a statement with a number or a checkable fact, tied to who said it and where.
- **Verdict**: Supported, Disputed, Contradicted or Unverified, produced by checks, confirmed by the user.
- **Evidence card**: one cited source span with its kind, location and fetch record.
- **Gap**: something the evidence does not cover, shown with next actions.
- **Sweep**: a surveillance run over the watchlist.
- **Receipt**: a hash that binds an exported file to its sources and run.
- **Evidence bundle**: an export folder with the output, sources and run log.
- **Egress**: any request that leaves the machine.
