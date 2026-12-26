# Lameh Desktop repo: features and architecture inventory

Scope: read-only reading of `/home/claude/lameh-desktop` (single commit `4870bda`, 2026-10-08). All sources are repo-relative paths. Nothing was built or run. "Inferred" marks conclusions not read directly. Secret values were not copied; only variable names are given.

Two corrections to the brief: `src-tauri/migrations` holds 57 SQL files (0001 to 0056, with two files numbered 0021), not 51; and `lib.rs` registers 178 Tauri commands (177 wrapped in `src/lib/ipc.ts`; `library_search` has no wrapper).

## 1. What are the user-facing surfaces and features in src/ (React)?

### Takeaway
The live UI is one shell (`src/components/shell/app-shell.tsx`, 3,214 lines) around a thread rail, a routed composer, a three-segment Workbench and a Sources screen. 39 of 121 non-test files under `src/` (most of `src/features/*`, including the Integrity Workbench panel) are not reachable from `src/main.tsx`, and about 44 of the 177 wrapped commands have no live UI caller.

### Cited Findings
- Entry: `main.tsx` renders `ReadinessProvider` then `AppShell`. All IPC goes through `src/lib/ipc.ts` (1,304 lines), the only file that calls `invoke`. State: one zustand store, `src/store/ui-store.ts`, persisted to localStorage key `lameh-desktop-ui-v2` (onboarding version, quick checks, sidebar collapsed, per-thread workbench open/segment, workbench width 320 to 620 px).
- Events listened: `auth-status-changed`, `reindex-status-changed`, `inference-status-changed`, `start-model-updated`, `conversation-progress`, `conversation-token`, `conversation-fetch`, `pack-updated`, `document-progress`, `document-progress-error` — `src/lib/ipc.ts`.
- Composer routing: every entry calls `route_input`, then branches on `terminal`, `skill`, `skill_choice`, `surveillance`, `coverage`, `dataset`, `dataset_choice` or `question`; a research-mode question runs `fetch_open_data` and account-document hydration in parallel before `send_thread_message` — `app-shell.tsx` `handleThreadEntry` (lines 1162 to 1270).
- Thread kinds are `surveillance | terminal | view | review` — `packages/contracts/src/ThreadKind.ts`.

Live surfaces (reachable from `main.tsx`):

| Surface | Main files | What it does | Tauri commands |
|---|---|---|---|
| Thread rail and shell | `shell/app-shell.tsx`, `threads/thread-list.tsx`, `palette/command-palette.tsx` | New thread, Sources, Find anything (Ctrl K), Settings, Getting started, pinned/recent threads, sample-workspace banner, account block | `list_threads`, `create_thread`, `set_thread_pinned`, `delete_thread`, `health`, `readiness`, `workspace_state`, `switch_workspace`, `reset_sample_workspace` |
| Guided start screen | `StartScreen` in `app-shell.tsx` | Composer with PDF/XLSX attach, pasted-table token, watchlist editor, "Companies to look at" idea tiles with "why", resume card, cached news list, Deep research toggle, availability strip (Local/Account/Public/Model) | `start_model`, `start_idea_trend_refresh`, `list_trend_articles`, `record_idea_event`, `dismiss_start_notice`, `set_ideas_enabled`, `import_manual_portfolio_entities`, `import_pasted_table`, `import_portfolio_workbook`, `import_local_pdf`, `import_thread_pdf`, `list_research_companies` |
| Thread composer and context | `threads/composer.tsx`, `company-mention-picker.tsx`, `context-chip.tsx`, `clarify-surface.tsx`, `message-context.tsx` | @-mention companies, slash skills, paste grid (`lib/paste.ts`), route preview, context pins | `route_input`, `send_thread_message`, `cancel_thread_message`, `retry_thread_message`, `get_thread_context`, `set_thread_context_pins`, `get_message_context`, `list_skills` |
| Answers | `threads/message-list.tsx`, `assistant-message.tsx`, `grounded-claims.tsx`, `evidence-records.tsx`, `thread-chart-block.tsx`, `dataset-table.tsx`, `answers/*`, `markdown/markdown-message.tsx`, `ui/gap-card.tsx`, `ui/receipt-list.tsx` | Grounded claims with citation chips, fetch receipts, gap cards with next actions, concept/coverage/dataset answer cards, streamed sanitised markdown | `list_thread_messages`, `get_fetch_report`, `dataset_answer`, `fetch_dataset`, `pin_dataset`, `export_dataset_appendix`, `suggest_dataset_mapping` |
| Follow-ups | `follow-ups/follow-up-bar.tsx` | Ranked next steps per answer (8 categories, readiness and cost labels) | `plan_follow_ups`, `run_follow_up`, `record_follow_up_event` |
| Surveillance stepper | inline `ThreadWorkspace`, `FindingsList`, `ModelEdgeReviewQueue` in `app-shell.tsx`; `ui/stepper.tsx` | Preflight, Sync, Detect, Review, Export; findings with dismiss/notes; relationship review queue | `run_preflight`, `sync_portfolio_sources`, `run_detection`, `replay_pinned_run`, `latest_run`, `list_findings`, `dismiss_finding`, `add_finding_note`, `list_finding_notes`, `save_report_export`, `list_model_edge_reviews`, `review_model_edge` |
| Terminal blocks | inline `TerminalHistory`, `PinnedViewCard`; `features/charts/chart-view.tsx` | Command output tables/charts, pin as live view, promote to reportable section | `execute_terminal_command`, `list_terminal_blocks`, `pin_terminal_block`, `promote_terminal_block`, `list_promoted_views`, `refresh_pinned_thread` |
| Workbench panel | `workbench/workbench-panel.tsx`, `evidence-segment.tsx`, `outputs-segment.tsx` (446), `coverage-segment.tsx`, `viewers/{image,markdown,xlsx}-viewer.tsx`, `evidence/evidence-pdf-preview.tsx`, `lib/pdf.ts` (pdfjs-dist) | Evidence cards with PDF page overlay; Outputs (artifact preview, versions, paragraph diff, refine, re-render); Coverage gaps | `list_artifacts`, `get_artifact`, `artifact_preview`, `read_artifact_bytes`, `open_artifact`, `save_artifact_as`, `regenerate_artifact`, `delete_artifact`, `save_chart_artifact`, `get_document_info`, `document_paragraph_diff`, `revise_document`, `refresh_document`, `plan_document`, `create_document_report`, `get_document_job`, `cancel_document_job`, `read_evidence_pdf` |
| Skills | `skills/skill-catalogue-dialog.tsx`, `skill-plan-confirmation.tsx`, `empty-thread-suggestions.tsx` | Catalogue of 60 skills, plan confirmation, run | `list_skills`, `plan_skill`, `execute_skill` |
| Reports | `documents/create-report-dialog.tsx`, `document-card.tsx` | Template, depth, formats, language, outline with ready/partial/stub nodes and unlock actions, optional "improve wording" | `plan_thread_document`, `plan_workspace_document`, `create_thread_document_report` |
| Sources screen | `views/sources-view.tsx`, `components/sources/*`, `data-library/explore/*` | Public source toggles, offline switch, pack status/refresh/import, egress log, Explore Saudi data (catalogue, dataset preview, host reachability banner), government coverage and discovery jobs, publication preview | `list_public_sources`, `set_public_source_enabled`, `public_offline`, `set_public_offline`, `list_public_egress`, `pack_status`, `refresh_packs`, `import_pack_file`, `import_library_pdf`, `import_register_html`, `browse_source_assets`, `source_assets_page`, `catalogue_sources`, `catalogue_page`, `source_items_page`, `source_register`, `host_reachability`, `sync_catalogues`, `import_catalogue_file`, `import_dataset_file`, `dataset_rows`, `government_coverage`, `government_discovery_jobs`, `government_discovery_control`, `publication_preview`, `publication_document`, `fetch_publication`, `import_publication_file`, `export_publication` |
| Dialogs and strips | `dialogs/auth-dialog.tsx`, `llm-configuration-dialog.tsx`, `ideas-settings-dialog.tsx`, `features/onboarding/*`, `threads/peer-picker-dialog.tsx`, `inference-strip.tsx`, `reindex-strip.tsx` | Clerk email-code sign-in; local model config; ideas settings; quick start and quick checks | `auth_status`, `send_clerk_email_code`, `verify_clerk_email_code`, `refresh_clerk_session`, `sign_out`, `inference_status`, `inference_configuration`, `configure_local_inference`, `refresh_inference_status`, `quick_inference_status`, `idea_settings`, `set_idea_preference`, `reset_idea_history_influence`, `restore_hidden_idea_company`, `reindex_status`, `egress_summary`, `save_egress_log` |

- Not mounted in the live shell (import-graph walk from `main.tsx`): `features/integrity/*` (Integrity Workbench with checks/sources/trace tabs), `features/reconcile/*` (disagreement card, reference links, alias review, currency comparison), `features/trace/value-trace.tsx`, `features/sources/source-panel.tsx`, `features/evidence/evidence-panel.tsx`, `features/findings/*`, `features/preflight/*`, `features/terminal/{composer,dataset-import,terminal-history,pinned-view-card,prompt-view-plan-card}.tsx`, `features/research/research-answer-card.tsx`, `features/runs/activity-stream.tsx`, `features/threads/{thread-workspace,use-workbench,new-thread-screen,start-screen,command-palette,thread-group}`, `features/auth/auth-strip.tsx`, `lib/commands.ts`, three `answers/*` cards and `viewers/pdf-viewer.tsx`. They are exercised only by tests, stories and `dev/integrity-preview.tsx`.
- Commands with no live UI caller (44, by import graph plus wrapper-name match): `run_check_suite`, `list_check_results`, `list_suites`, `save_suite`, `check_coverage`, `source_matrix`, `freshness_map`, `list_disagreements`, `resolve_disagreement`, `trace_value`, `citation_details`, `sync_public_source`, the reference link/alias set (6), `import_analyst_csv`, `build_research_answer`, `authorize_research_export`, `parse_terminal_command`, `terminal_catalogue`, `plan_prompt_view`, `select_skill`, `run_playbook`, `concept_catalogue`, `catalogue_search`, `browse_catalogue`, `catalogue_datasets`, `catalogue_categories`, `coverage_for`, `dataset_links`, `enforcement_history`, `promotion_queue`, `export_promotion_queue`, `rebuild_dataset_lineage`, `publications_page`, alias-table import/export/merge (3), `export_findings_workbook`, `save_original_evidence`, `resumable_document_jobs`.

### Inferences
- The integrity functions are still reachable by typing terminal mnemonics (CHECK, RECON, SOURCES, TRACE, FRESH, DIFF, WHY, VERIFY) into the unified composer, because `route_input` returns a `terminal` route; only the dedicated panel UI is orphaned (inferred from the router and import graph).
- `src-tauri/capabilities/default.json` grants only `core:default`, yet live components call `@tauri-apps/plugin-dialog` (`open`, `save`), `plugin-fs` (`readFile`) and `plugin-opener` (`openUrl`). Under Tauri v2 ACL these need plugin permissions, so those calls would likely be denied as shipped (inferred; not run).

### Gaps
- Visual behaviour was not rendered; descriptions come from JSX strings and handler names.

## 2. What does the Rust side do (modules, crates, config, schema)?

### Takeaway
A single crate `lameh_desktop_lib` (297 `.rs` files, 126,385 lines) owns all network, storage, parsing, checks, rendering and inference; the WebView has a deny-by-default CSP. Two SQLite files with independent failure domains hold private (`lameh.sqlite`) and public (`reference.sqlite`) data, plus a separate sample workspace database.

### Cited Findings
- Tauri config: product "Lameh Desktop", identifier `ai.lameh.desktop`, window 1440x900 (min 1060x680), CSP `default-src 'none'` with `connect-src 'self' ipc:`, bundles `resources/saudi-starter-v2.zip`; capability `default` covers windows `main`, `thread-*` with `core:default` only — `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`.
- Plugins: single-instance, dialog, fs, notification, opener, window-state. Startup tasks: open stores, seed government coverage, install the bundled starter zip, 60-second government discovery loop, DataSaudi and pack refresh when not offline, inference probe, requested reindex, resume document jobs, 60-second automation tick with OS notifications — `src-tauri/src/lib.rs`.
- Key crates: tauri 2.11.5; rusqlite 0.40.1 (bundled, backup); sqlite-vec =0.1.7-alpha.10; reqwest 0.13.4 (rustls, stream); tokio 1.53.1; serde_json 1.0.151 (arbitrary_precision); rust_decimal 1.42.1; petgraph 0.8.3; calamine 0.36.1 and rust_xlsxwriter 0.96.0; docx-rs 0.4.22; lopdf 0.44.0, hayro 0.7.1, printpdf 0.12.4, subsetter 0.2.6; rustybuzz 0.20.1, unicode-bidi 0.3.18, hypher 0.1.7, ttf-parser 0.25.1; quick-xml 0.41.0; csv 1.4.0; keyring 4.1.6; ts-rs 12.0.1; schemars 1.2.2; sha2 0.11.0; zip 4.6.1; `windows` 0.61.3 (Media_Ocr) on Windows only. Edition 2024, rust 1.97 — `src-tauri/Cargo.toml`.

| Module (files / lines) | Role |
|---|---|
| `commands.rs` + `commands/integrity.rs` (6,336) | 178 `#[tauri::command]` handlers |
| `runtime/` (68 / 45,951) | Threads, router, turn resolution, grounding (2,994), terminal DSL (3,798), run DAG, surveillance, detectors, findings, receipts, reports, follow-ups, ideas (3,192), trends, idea screens, automation, PDF/DOCX/OCR/workbook/paste import, BFF sync (3,940), claim and relationship extraction |
| `skills/` (29 / 16,860) | Registry of 60 skills, select/plan/execute, resolvers (4,847), renderers for DOCX, XLSX, PDF, PPTX, SVG, PNG and a custom layout engine |
| `coverage/` (30 / 10,448) | Saudi catalogue, government discovery, publications, dataset fetch/profile/lineage/promotion, starter pack, reachability |
| `documents/` (24 / 8,996) | Blueprints for 12 templates, planner, composer, producers (Beneish, Altman, Benford and others), QA, enrichment, jobs |
| `sources/` (25 / 6,065) | Source registry, allowlisted HTTP client with fetch log and cache, 12 connectors, ECB history, GLEIF hierarchy |
| `llm/` (11 / 5,277) | OpenAI-compatible client, preflight, policy, harness budgets, prompts, audit, cache |
| `opendata/` (19 / 4,073) | Per-turn public fetch, Saudi packs (manifest, sync, derive, reconcile, readiness) |
| `models/` (17 / 3,799) | Standard financial models registry, claims store, resolution, currency reviews, reference links/aliases |
| `index/` (9 / 3,425) | Database, migrations, FTS5 + vec search, ingest, embedding, sample workspace |
| `checks/` (14 / 2,960) | 14 deterministic checks in four families, suites, engine, snapshots |
| `charts/`, `adapters/`, `playbooks/`, `api/`, `auth/`, `research/`, `library/`, `graph/`, `concepts/` | Chart spec/validation; BFF JSON adapters; 13 playbooks; BFF client; Clerk auth; cited research answers; government document library; petgraph portfolio graph and entity resolution; 68 bilingual Saudi concepts |

- Search index: `chunks` + FTS5 (`unicode61`) + `chunks_vec` (vec0, FLOAT[768]). The embedder is a deterministic hashed word and character n-gram model `lameh-local-ngram-768-v1` with no network or model download — `migrations/0001_initial.sql`, `src-tauri/src/index/embedding.rs`.
- Stores: `reference.sqlite` opens first; a corrupt portfolio file falls back to an in-memory store and never overwrites the original; the reference DB is attached to the portfolio connection. Portfolio schema `CURRENT_VERSION = 56`; reference uses 0018 to 0021 plus `sources/schema.sql`, `opendata/packs/schema.sql`, 0055 and `coverage/government_schema.sql`, fixed at user_version 21 — `index/stores.rs`, `index/schema.rs`, `index/database.rs`.

Schema by domain (`src-tauri/migrations/*.sql`):

| Domain | Tables (migration) |
|---|---|
| Core index | `app_metadata`, `documents`, `chunks`, `chunks_fts`, `chunks_vec`, `facts`, `derived_cache` (0001); OCR columns on `chunks` (0031) |
| Entities and graph | `entities`, `alias_decisions`, `edges`, `adapter_contracts` (0001); `resolution_gaps` (0006); adapter id/version on edges (0007); `edge_review_decisions` (0009); `entity_identifiers` (0032) |
| Runs and findings | `runs`, `run_steps`, `findings`, `dismissals` (0001); `run_step_dependencies`, `finding_notes` (0002); `findings_v3` (0003); `review_thresholds` (0037) |
| Threads and conversation | `threads` (0001); `thread_blocks` (0005); `thread_documents`, `thread_messages`, `thread_account_documents` (0022 to 0024); `conversation_turns` (0027); `thread_message_grounding` (0028); `thread_message_response` (0033); `thread_state_versions`, `thread_message_resolution`, `thread_message_context_trace` (0056) |
| Claims, checks, disagreements | `standard_models`, `model_aliases` (0012); `sources`, `source_coverage` (0013); `fact_claims`, `fact_claim_versions`, `fact_claims_unmapped`, `resolved_facts`, view `facts_compat` (0014); `check_runs`, `check_results`, `document_claims` (0015); `disagreements`, `resolution_decisions` (0016); `check_suites`, `research_answers` (0017); `currency_reviews` and append-only decisions (0020); `analyst_datasets` (0021) |
| Reference store | Mirrors of the above plus `fetch_log`, `response_cache`, `source_failures`, `entity_alias_candidates` (0018, 0019, 0021_reference_fetch_urls) |
| Open data | `opendata_snapshots` (never-delete), `opendata_records`, `source_preferences`, `open_data_settings`, `thread_message_fetch_reports` (0032) |
| Saudi packs and library | `pack_sources`, `pack_series`, `pack_observations` (append-only), view `pack_current`, `pack_revisions`, `pack_derived`, `pack_reconciliations`, `pack_readiness`, `registry_entries`, `library_meta`, `library_anchors` (0053); `library_passages` + FTS (0054) |
| Saudi coverage | `catalogue_sources`, `dataset_catalogue` + FTS + vec, `catalogue_snapshots`, `dataset_tables`, `dataset_rows`, `dataset_links`, `promotion_queue`, `pinned_datasets`, `host_reachability` (0055) |
| Artifacts and documents | `view_artifacts` (0008); `artifacts` (0029) with versions (0035) and retention (0043, 0044 `artifacts_retained`); `document_jobs`, `document_job_steps` (0036, 0038, 0045, 0046) |
| Automations | `automations` (kinds `scheduled_surveillance`, `watchlist_monitor`), `automation_events`, `skill_recipes` (0030) |
| Follow-ups | `follow_ups`, `follow_up_events`, `data_epoch` (0034) |
| Guided start and trends | `universe_companies`, `trend_signals`, `interest_events`, `idea_events`, `idea_preferences`, `start_model_cache`, `pasted_tables`, `pasted_cells` (0039); `trend_refresh_state` (0047); `trend_articles` (0048); `interest_topic_events` + triggers (0050); `idea_screen_observations` (0051); `universe_company_aliases` (0052) |
| Lameh account cache | `view_analysis_cache` (0025), `view_analysis_catalog` (0026), `documents.remote_file_key` (0010) |
| Audit | `egress_log` (0001, 0011, 0056 prompt id/version) |

### Inferences
- History is append-only by design: many `*_never_delete` / `*_never_update` triggers and thread/artifact retention triggers (0041, 0043, 0044) archive rather than delete.

### Gaps
- Column-level schemas were read only for 0001 and 0030; other migrations are summarised by table name.

## 3. Which public/open data sources are already integrated?

### Takeaway
Eighteen public sources are registered; the 16 working ones need no API key. Only Etimad (no verified endpoint) and OpenSanctions (commercial licence + key) are gated. All public traffic goes through one allowlisted, logged, offline-switchable HTTP client that sends no portfolio or auth state.

### Cited Findings
- HTTP client: per-source host allowlist, redirect checks, public-DNS and robots checks on government-discovery fetches, one request per second per host, `fetch_log` + `response_cache` with SHA-256 validation, global offline flag — `src-tauri/src/sources/http.rs`, `sources/registry.rs` (`host_allowed`).

| Source id | Endpoint | Key | Used for |
|---|---|---|---|
| `sec_edgar` | `www.sec.gov/files/company_tickers.json`; `data.sec.gov/api/xbrl/companyfacts/CIK{cik}.json` | No; contact User-Agent, override `LAMEH_SEC_USER_AGENT` | Company financial claims (40 mapped models) |
| `gleif` | `api.gleif.org/api/v1/lei-records` (+ parents/children, paginated) | No (CC0) | LEI identity, accounting parent/child hierarchy |
| `ecb_fx` | `www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml`; history via `data-api.ecb.europa.eu` | No | FX for currency normalisation checks |
| `imf` | `www.imf.org/external/datamapper/api/v2/{indicator}/{country}` | No | Macro models |
| `worldbank` | `api.worldbank.org/v2/country/{c}/indicator/{i}?format=json` | No (CC BY 4.0) | Macro models |
| `ofac` | `sanctionslistservice.ofac.treas.gov/.../exports/SDN.XML` | No | Sanctions screening |
| `un_sanctions` | `scsanctions.un.org/resources/xml/en/consolidated.xml` | No | Sanctions screening |
| `wikidata` | `www.wikidata.org/w/api.php`; SPARQL in xtask | No | Entity identity; Tadawul universe |
| `gdelt_doc` | `api.gdeltproject.org/api/v2/doc/doc` | No | News trend signals and articles for ideas |
| `wikimedia_pageviews` | `wikimedia.org/api/rest_v1/metrics/pageviews/per-article/` | No; contact User-Agent | Attention trend signals |
| `datasaudi` | `api.datasaudi.sa/tesseract/cubes`, `data.jsonrecords` | No | Saudi cubes (GASTAT-sourced) and packs |
| `nsdp_sdmx` | `mof.gov.sa/en/NSDP/SDMX/` | No | Saudi National Summary Data Page macro series |
| `sama_stat` | `www.sama.gov.sa` report pages/tables | No | SAMA statistical series |
| `cma_open_data` | `cma.gov.sa/.../opendata/Pages/default.aspx` (XLSX) | No | CMA open data workbooks |
| `saudi_registers` | `cma.gov.sa`, `www.sama.gov.sa` HTML registers | No | Auditor and licence register checks |
| `saudi_documents` | MoF, SAMA, CRSD, IA, MEP, UQN listing pages (PDF) | No | Government document library with FTS passages |
| `etimad` | none shipped; needs `LAMEH_ETIMAD_CSV_URL`, `LAMEH_ETIMAD_COLUMNS` | Config | Public tenders (parser only) |
| `opensanctions` | `api.opensanctions.org/entities/{id}` | `LAMEH_OPENSANCTIONS_LICENSE`, `LAMEH_OPENSANCTIONS_API_KEY` | Secondary sanctions aggregator (disabled) |

- Catalogue-level Saudi coverage connectors: KAPSARC (`datasource.kapsarc.org/api/explore/v2.1`), ODP (`open.data.gov.sa`, import-only parser), GASTAT publications (`www.stats.gov.sa`), ministry pages (MoT, MoMAH, MISA, IA, SIDF, SDB, Kafalah), and catalogue pointers to IMF SDMX, World Bank, ILO, UN Comtrade, JODI, UNCTAD — `src-tauri/src/coverage/connectors/*.rs`.
- `coverage/register.json` lists 75 sources with observed reachability from the author's location: 43 reachable, 13 geo-fenced, 6 WAF 403, 6 challenge, 2 robots-blocked.
- Bundled offline data: `resources/saudi-starter-v2.zip` (11 MB, version `saudi-starter-v2-2026-10-06`, 22 datasets, 11 sectors); `assets/universe/tadawul.json` (185 issuers from Wikidata); `sample/workspace.json` (3 fictional companies, 12 edges).
- Fixtures: `fixtures/public` (ECB daily/history, GLEIF LEI and 4 child pages, SEC AAPL companyfacts 3.8 MB, SEC tickers), `fixtures/opendata` (IMF, World Bank, OFAC, UN, Wikidata), `fixtures/coverage` (CMA, CRSD, DataSaudi, GASTAT, IA, KAPSARC, ODP archive shapes, SAMA, profiler CSV); four root fixtures are BFF response shapes. Examples: `acquire_saudi_starter.rs`, `public_reference_smoke.rs`, `sec_reference_smoke.rs`, `ecb_history_smoke.rs`, `government_discovery_smoke.rs`, `integrity_ui_fixture.rs`.

### Inferences
- Tadawul has no public connector: the issuer universe comes from Wikidata, and announcements come only through the private BFF.

### Gaps
- No live endpoint was probed. ODP is recorded as geo-fenced outside Saudi Arabia and has only archive-shape fixtures.

## 4. How does inference work, and what do the domain terms mean here?

### Takeaway
Inference is optional and local-first: any OpenAI-compatible endpoint is probed for exact model, context length, JSON-schema output and tool calling, and with no model the app runs a complete deterministic path. Models never emit numbers; they fill placeholders and pick from Rust-built lists, and Rust verifies every output.

### Cited Findings
- Config: UI accepts only local or private-network base URLs (`configure_local_inference`, stored in `app_metadata.local_inference_config`; bare URL gets `/v1`); default model id `qwen/qwen3.5-9b`. Managed or cloud deployments come from `LAMEH_LLM_*`, `LAMEH_CLOUD_*`, `LAMEH_OPENROUTER_*` env vars; tier is derived from the host (loopback/private = local) — `src-tauri/src/llm/preflight.rs`, `llm/policy.rs`.
- Probe: model listing (`/v1/models`, plus LM Studio native `/api/v1/models` for loaded context), plain chat, structured JSON-schema completion, forced tool call `lameh_preflight_ack`; minimum context 8,192; result `InferenceStatus` with `toolCallShape` = `openai | xml | broken` — `llm/preflight.rs`, `packages/contracts/src/ToolCallShape.ts`.
- Per call-site token budgets (for example Grounding 4,000 in / 768 out; Choose 600 / 8); EntailmentJudgement and PortfolioMembership refuse models entirely — `llm/harness.rs`.
- Prompts are versioned specs (`resolve_turn`, `grounding_claims`, `thread_conversation`, `finding_narration`, `skill_selection`, `skill_planning`, `skill_narration`, `document_slot`, `claim_extraction`, `relationship_extraction`, `choose`) that forbid digits and use `{Vn}` placeholders — `llm/prompts.rs`.
- Agent tool calls: `ToolCall` enum (`integrity_query`, `query_facts`, `query_graph`, `run_detector`, `search_index`, `resolve_entity`, `build_evidence_table`, `compute`, `compare`, `emit_finding`, `emit_interpretation`, `emit_section`, `emit_blind_spot`) with role permissions Extractor, Verifier, Composer, Chat, Analyst — `runtime/tools.rs`.
- Every model call is logged to `egress_log`; cloud use needs a recorded approver and entity pseudonymisation — `llm/client.rs`, `llm/audit.rs`, `llm/policy.rs`.

| Term | Meaning in this codebase | Where |
|---|---|---|
| Deterministic mode | With no model, detection, facts, evidence tables, reports and search work; only narration and model-assisted claim/relationship extraction are unavailable | `llm/preflight.rs` `model_features`, `grounding.rs` `compose_deterministic_answer` |
| Grounding | collect evidence cards, compose claims, `verify` each against offered cards, render; charts suggested from cards | `runtime/grounding.rs` |
| Router / planner | `router::route` classifies input (mnemonics, skills, surveillance, coverage, dataset, question) into `RoutedInput` with an `IntentFrame`; `resolve_turn` fills context | `runtime/router.rs`, `resolve_turn.rs`, `thread_state.rs` |
| Skills | 60 registered manifests in 6 categories (Analysis 15, Deliverable 13, Surveillance 12, Extraction 7, Research 7, Automation 6); 25 run without a model (`requiresInference = false`), 35 need one, 23 narrate; maturity 5 Stable, rest Beta; select, plan, execute to artifacts | `skills/registry.rs` |
| Run DAG | 11 steps: scope, preflight, sync, reconcile, detect, check, rank, narrate, self_check, review, export; resumable, replayable | `runtime/run.rs`, `run_integrity.rs`, `surveillance.rs` |
| Detectors | Circular revenue, counterparty concentration, contagion; earnings quality, receivables vs revenue; register, licence and enforcement checks | `runtime/detectors.rs`, `financial_detectors.rs`, `public_detectors.rs` |
| Terminal blocks | Persisted results of a closed DSL: DATASET, DES, FA, CP, VS, CYCLE, CONC, COVERAGE, REPORT, DOC, CHECK, RECON, SOURCES, TRACE, FRESH, DIFF, WHY, VERIFY, with pipes where/sort/limit/select/group/bucket/derive/chart/table/export | `runtime/terminal.rs`, `command_catalogue.rs` |
| Integrity workbench | 14 checks in families internal consistency, cross-source, freshness, claim-vs-source; suites `quarterly_close`, `onboarding`, `pre_report` | `checks/registry.rs`, `checks/suite.rs` |
| Reconcile | Multiple `fact_claims` per fact resolved by authority tier; disagreements with audited analyst decisions; ECB-based currency comparisons | `models/store.rs`, `checks/reconcile.rs`, `checks/fx.rs` |
| Trace / WHY | Value lineage for a claim or finding from frozen run snapshots | `runtime/lineage.rs`, `finding_lineage.rs` |
| Preflight | Run step that reports blind spots before sync/detect (separate from LLM preflight) | `runtime/preflight.rs` |
| Readiness | Cheap local snapshot: DB health, counts, sign-in, BFF and inference state | `runtime/readiness.rs` |
| Receipts | Unsigned SHA-256 bindings of report bytes and metadata; VERIFY re-checks | `runtime/receipt.rs` |
| View Analysis | Lameh's structured financial-statement export per company, fetched via BFF/bridge and cached as facts | `runtime/workbook.rs`, `runtime/sync.rs` |
| Adapter edges / graph | Relationship edges derived from BFF JSON (related parties, board facts, announcement second parties, tenders, bankruptcy) into a petgraph portfolio graph; model-extracted edges need analyst review | `adapters/*`, `graph/mod.rs`, `runtime/edge_reviews.rs` |
| Knowledge Graph | A feature-flagged Next.js view in `apps/web` only, not part of the desktop app | `docs/knowledge-graph.md` |
| Document jobs / templates | 12 templates (integrity review, investment memo, credit memo, IC paper, company brief, portfolio one-pager, surveillance report, red-flag checklist, check report, market brief, board deck, data appendix); depths brief to exhaustive; job states planned, running, delivered, enriching, completed, failed, cancelled | `documents/blueprints/mod.rs`, `documents/job.rs` |
| Doc-gallery | Ignored test that renders every template and an HTML contact sheet | `src-tauri/tests/doc_gallery.rs` |
| Automations | 60-second tick runs due `scheduled_surveillance` and `watchlist_monitor`; saved views and skill recipes are also persisted; OS notification on new findings | `runtime/automation.rs` |
| Trends / topic interest / idea screens | Universe-wide GDELT and Wikimedia refresh planned from `universe_companies` only; local interest events from threads and artifacts; cheap local detector screens; ranked idea tiles | `runtime/trends.rs`, `ideas.rs`, `idea_screens.rs` |
| Playbooks and concepts | 13 JSON playbooks (macro snapshot, rate environment, fiscal tracker, auditor check and others) over 68 bilingual Saudi concepts | `playbooks/catalogue/*.json`, `concepts/saudi.json` |

### Inferences
- OCR is Windows-only today (`Windows.Media.Ocr`); other platforms return an explicit "available on Windows only" error — `runtime/ocr.rs`.
- The 30 September audit says 12 skill manifests reuse another skill's resolver; the registry now declares only four shared engines (`shared_engine` in `skills/registry.rs`), and resolver-level reuse in `skills/resolve.rs` was not re-verified.

### Gaps
- Streaming and XML tool-call fallback paths in `llm/client.rs` (1,825 lines) were not read in detail.

## 5. What does xtask do, and what tests exist?

### Takeaway
`xtask/src/main.rs` (1,834 lines) is the only dev interface, fronted by `justfile`. Tests: 644 Rust test attributes in `src-tauri/src`, 22 in `src-tauri/tests`, 45 Vitest files with 127 cases, 17 Storybook stories.

### Cited Findings
| Task | Action |
|---|---|
| `dev`, `build` | `pnpm desktop:dev` / `desktop:build` (Tauri) |
| `test` | `pnpm test` (Vitest), `cargo test` for `src-tauri`, then `tsc` and three Vitest files for the `apps/web` desktop proxy |
| `doctor` | Checks tools, WebView libraries and configuration |
| `reset-db`, `reindex` | Delete the local database; request a rebuild on next launch |
| `verify-artifacts` | Scan built artifacts for server-only secret identifiers |
| `gen-types` | Regenerate `packages/contracts/src` (298 files) via ts-rs |
| `universe [--account-json]` | Rebuild `tadawul.json` from Wikidata SPARQL |
| `eval [--model]`, `eval never-stuck` | Context-conversation tests plus five live grounding trials per case; offline follow-up walk |
| `doc-gallery`, `sample-data` | Render all templates; validate fictional names (Tadawul, GLEIF) and generate the sample workspace |
| `saudi-verify`, `saudi-record [--geo]`, `discover-archive <host>` | robots.txt audit of manifest URLs; refresh parser fixtures; list Internet Archive captures |

- Integration tests: `context_conversations.rs`, `coverage.rs`, `doc_gallery.rs`, `generated_artifacts.rs`, `harness.rs` with JSON cases (grounding, charts, selection, skills, coverage routing), `harness/never_stuck.rs`, `sample_data.rs`, `starter_pack_offline.rs` — `src-tauri/tests/`.
- CI: `desktop-ci.yml` on Ubuntu 24.04, Windows 2025, macOS 15; `desktop-release.yml` signs Windows and macOS builds — `.github/workflows/`.

### Gaps
- Tests were not executed; counts are attribute and file counts.

## 6. Which features depend on Lameh's private backend?

### Takeaway
Three private services are involved: Clerk at `clerk.lameh.ai`, the BFF at `core.lameh.ai` (`/api/desktop/*`, implemented in `apps/web`), and the analysis bridge at `lameh-desktop-bridge.vercel.app`. They supply account companies, filings, structured financials, relationship data and Tadawul disclosures; everything else is local or public.

### Cited Findings
- Auth: Clerk Frontend API with `email_code`; native client token in the OS keyring (service `ai.lameh.desktop`), short-lived JWT in memory — `src-tauri/src/auth/mod.rs`.
- BFF client defaults and overrides `LAMEH_DESKTOP_BFF_URL`, `LAMEH_DESKTOP_ANALYSIS_BRIDGE_URL`, `LAMEH_DESKTOP_ORGANIZATION_ID`; signed PDF downloads only from Google Cloud Storage hosts — `src-tauri/src/api/client.rs`.
- BFF routes: `apps/web/src/app/api/desktop/[service]/[...path]/route.ts`, `blob/sign/route.ts`, `_lib/proxy-policy.ts` (allowlist over services orchestrator, borrower, tadawul, tender, bankruptcy). Bridge: `apps/desktop-bridge/src/app/api/analysis/view/[companyName]/route.ts` verifies the Clerk JWT and proxies `v0/fs-analysis/by-company/{name}` using server-side `X_API_KEY`.

| Feature | Private dependency | Local-only effect / replacement |
|---|---|---|
| Sign-in dialog, account block, `auth_*`, Clerk commands | Clerk | Remove |
| `sync_portfolio_sources` (Sync step) | BFF: companies, borrower documents, Tadawul companies and sectors, FS analysis, board analysis, bounding boxes, announcements, tenders, bankruptcy | Replace with local import (workbook, PDF, CSV) and public connectors (SEC, GLEIF) |
| `start_view_analysis_catalog_sync`, `ensure_query_view_analysis` (before each question) | Bridge + BFF | Drop, or replace with local statement extraction |
| `matching_account_documents`, `read_account_document_pdf`, remote branch of `read_evidence_pdf` | BFF `blob/sign` + GCS | Local PDFs only |
| Adapter edges (related parties, board facts, second parties, tenders, bankruptcy) | BFF JSON shapes | Need local or public relationship sources; model-assisted relationship extraction from PDFs exists |
| Detectors on graph edges; `run_detection` sync phase | Edges from BFF | Detectors work on any locally present edges; sync is recorded as unavailable |
| Idea badge "disclosures" (`trends::refresh_disclosures`) | BFF Tadawul announcements | Drop or find a public feed |
| Sources `lameh_bff`, `tadawul`, `tender`, `bankruptcy` (credential `organization_session`) | Session | Report as unavailable |
| Sample workspace | None; account and public network are blocked inside it | Works offline |
| Fully local today | PDF/XLSX/DOCX/CSV/paste import, index and search, terminal DSL, checks, reconcile, trace, skills and renderers, documents, follow-ups, automations, ideas scoring, local inference | Unchanged |
| Public network, no Lameh servers | All connectors in section 3, packs, catalogue, government discovery, trend refresh | Unchanged |

### Inferences
- `apps/web` (1,383 files, about 228k code lines) is the existing Lameh Next.js product (modules such as fs-analysis, board-analysis, tabulator, chart-builder, knowledge-graph); the desktop needs none of it at runtime except two font files that Rust embeds from `apps/web/public/standard_fonts` (JannaLT and Liberation Sans, `skills/render/layout/font.rs`). A fork must relocate these, and JannaLT's licence should be checked (inferred risk).
- The README says the token is "kept only in memory", while the code also stores a Clerk client token in the keyring; both hold for different tokens.

### Gaps
- Upstream Lameh service behaviour is visible only through request shapes and fixtures.

## 7. What do the handoff and design docs say is done versus planned?

### Takeaway
The docs record the Integrity Workbench and the local harness as implemented and tested; the open-data/UX handoff describes gaps that the current tree has since largely closed. Knowledge Graph and Vendo handoffs concern `apps/web`, not the desktop.

### Cited Findings
- `docs/CODEX_CHECKPOINT.md`: commit 357d7ef pushed; `cargo xtask test` 513 passed (442 native, 46 UI, 25 backend); 134 bindings; Windows MSI/NSIS built; ECB, GLEIF, SEC live probes passed; Etimad and OpenSanctions await external configuration; migrations then at 21.
- `docs/integrity-workbench.md` (30 Sep 2026): WP-00 to WP-13, WP-02B and seven workflows implemented; receipts are unsigned SHA-256 bindings; OpenBB is reference only, never a dependency.
- `CODEX_OPEN_DATA_UX_HANDOFF.md` (722 lines): audit found the composer unrouted, no public data, flattened typography, 622 hex literals; plans W1 wiring, W2 open data layer, W3 small-model harness for Qwen3.5-9B, W4 UX, W5 UI system. Current code has `route_input`, public connectors, Sources view, fetch receipts, gap cards, tokens and Storybook, so W1 to W4 are at least partly landed (inferred by comparing code to the doc).
- `CODEX_DESKTOP_HANDOFF.md` (3,063 lines): original build spec (architecture, auth, local index, LLM layer, orchestration, receipts, detectors, views, terminal, UI, security, phases). `CODEX_LOCAL_HARNESS_HANDOFF.md` (1,634 lines): workstreams A to G (citation loop, skill harness, PDF layout engine, Workbench, rich responses, discoverability, catalogue).
- `BACKEND_DESKTOP_REQUIREMENTS.md`: asks of the backend team (org isolation, change detection without 30 MB downloads, data with provenance). `KNOWLEDGE_GRAPH_CODEX_HANDOFF.md` and `VENDO_CODEX_HANDOFF.md`: web-app features.
- ADR 0001: in-process deterministic PDF layout on `printpdf` with rustybuzz and bidi, tagged PDF; Typst rejected. ADR 0002: streamed markdown via sanitised `react-markdown`; grounded claims shown only after verification.

### Gaps
- Large handoffs were skimmed by headings and opening sections only; no doc covers migrations 0039 to 0056 (guided start, trends, Saudi packs and coverage, conversation context), so their status comes from code alone.

## 8. What is the design system in the desktop app?

### Takeaway
Dark-only, dense and low-radius, with a green accent; tokens exist but most styling is a single hand-written stylesheet with many literal colours.

### Cited Findings
- Tokens (`design/tokens.json`, generated to `src/styles/tokens.css`): background `#0b0d0f`, rail `#101315`, surface `#121517`, panel `#161a1d`, raised `#1a1f22`, border `#292f33`, text `#f1f3f4`, soft text `#bec1c5`, muted `#7f898f`, accent `#00d991`, danger `#f87171`, warning `#f6c85f`, blue `#76a9fa`; type 11/12/13/15/18 px; weights 400/500/600.
- `src/styles.css` (1,838 lines): `color-scheme: dark` with no light theme; font stack `Inter, ui-sans-serif, system`; monospace for exact values; rail 282 px (68 collapsed); radii mostly 3 to 6 px with 999 px pills; most used sizes 11, 8, 9, 8.5 and 10 px; 1,023 hex literals (674 unique) against 461 `var(--…)` uses; Tailwind v4 imported but class-name CSS dominates.
- Artifact theme is separate (`skills/render/theme.rs` generated to `src/lib/theme.generated.ts`): accent `#59BE97`, dark surfaces, and white-paper print tokens for PDF.
- Primitives in `src/ui`: Button, IconButton, Chip, CitationChip, Panel, SegmentedControl, Dialog, EmptyState, ChartFrame, DataTable, GapCard, InterpretationBar, ReceiptList, SourceBadge, Stepper. Icons: lucide-react. Charts: Recharts 3.10.1.
- `lameh-design-system/lameh-design-system-llm.md`: dense, dark, financial; panel padding 6 to 10 px, gaps 4 to 8 px, title rows 34 to 42 px, radii 2 to 4 px; never round or abbreviate financial numbers.

### Inferences
- No web font file is bundled and the CSP allows `font-src 'self'` only, so Inter renders only if installed; otherwise the system font is used.

### Gaps
- No rendered screenshots were inspected; `lameh_design_system_standalone.html` and the PNG were not opened.

## 9. Rough size

### Takeaway
About 150k lines of first-party desktop code, 84% of it Rust.

### Cited Findings
| Area | Files | Code lines |
|---|---|---|
| `src/` (React, incl. tests and stories) | 186 | 19,556 (15,918 non-test; `app-shell.tsx` 3,214; `styles.css` 1,838) |
| `src-tauri/src` | 328 (297 `.rs`) | 126,385 |
| `src-tauri/migrations` | 57 | 2,088 |
| `src-tauri/tests` + `examples` | 34 + 6 | 3,220 + 946 |
| `packages/contracts/src` (generated) | 298 | 1,515 |
| `xtask` | 3 | 1,834 |
| `apps/desktop-bridge` | 11 | 366 |
| `apps/web` | 1,383 | 227,799 |

Counts from `find` and `wc -l` over ts, tsx, rs, css, sql, js files, excluding `node_modules`, `target`, `.next`.
