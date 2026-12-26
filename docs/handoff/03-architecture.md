# 03 · Architecture

Facts about the source repo come from a read-only audit of commit `4870bda` (8 Oct 2026). Nothing in it was built or run during planning, so treat counts as a guide and re-check paths with `grep` before editing. Versions of outside components were read on 24 and 25 Dec 2026; confirm them at install time.

## The source as it stands

| Area | Size | Role |
|---|---|---|
| `src/` | 186 files, about 19,500 lines | React 19 + Vite + Tailwind v4 WebView. One zustand store. All IPC through `src/lib/ipc.ts` |
| `src-tauri/src` | 297 Rust files, about 126,000 lines | Everything else: storage, network, parsing, checks, rendering, inference |
| `src-tauri/migrations` | 57 SQL files, schema version 56 | Two SQLite stores: private (`lameh.sqlite`) and public reference (`reference.sqlite`), plus a sample workspace |
| `packages/contracts/src` | 298 generated files | TypeScript types generated from Rust by ts-rs |
| `xtask` | 1,834 lines | The only dev interface, fronted by `justfile` |
| `apps/web`, `apps/desktop-bridge` | 1,394 files | Lameh's web product and a server proxy. Not part of the desktop runtime. Deleted in M0 |

Key design already in place, and kept:

- WebView has CSP `default-src 'none'` and only talks to Rust over IPC. 178 Tauri commands.
- Search: FTS5 plus `sqlite-vec` with a deterministic hashed n-gram embedder (768 dimensions, no download).
- Inference is optional. Any OpenAI-compatible endpoint is probed for model, context length (minimum 8,192), JSON-schema output and tool-call shape. Prompts forbid digits and use `{Vn}` placeholders; Rust fills and verifies.
- 60 skills, 12 document templates, 14 deterministic checks in three suites, 13 playbooks, an 11-step resumable run DAG, a terminal language with 18 commands.
- A public-data HTTP client with a per-source host allowlist, robots and DNS checks, one request per second per host, response cache and fetch log.
- Append-only history tables and receipts (SHA-256 bindings of exported files).

Known defects to fix on the way (found by reading, not by running):

1. `src-tauri/capabilities/default.json` grants only `core:default`, but the UI calls the dialog, fs and opener plugins. Add the plugin permissions (M0-T12).
2. OCR is Windows-only (`Windows.Media.Ocr`). Other platforms return an error. Cross-platform OCR arrives in M4.
3. 39 of 121 non-test files under `src/` are not reachable from `main.tsx`, including the whole Integrity Workbench, reconcile and trace UI. About 44 commands have no UI caller. M2 and M3 wire these up; do not delete them in M0.
4. `src/components/shell/app-shell.tsx` is 3,214 lines and holds the shell, start screen, thread workspace, findings list and terminal history inline. M1 splits it.
5. `src/styles.css` has about 1,000 colour literals and is dark-only. M1 replaces it with tokens.
6. The Rust renderer embeds fonts from `apps/web/public/standard_fonts/` and one of them (Janna LT) has no licence file. M0 relocates and replaces them.

## What is removed in M0

| Removed | Why | Replacement |
|---|---|---|
| `src-tauri/src/auth/` (Clerk email-code client, 886 lines) and five auth commands | Login | `identity.rs` with one constant local identity |
| `src-tauri/src/api/` (BFF and bridge client) | Lameh servers | None |
| `src-tauri/src/runtime/sync.rs` (3,940 lines) | Account sync | Local import plus public connectors |
| `src-tauri/src/adapters/` (BFF JSON parsers) | Private schemas | Keep `DerivedFact` and `AdapterCoverage` by moving them into `models/` first |
| View Analysis sync and the "Template S" workbook parser | Lameh export format | User-supplied workbooks through `parse_portfolio` |
| Sources `lameh_bff`, `tadawul`, `tender`, `bankruptcy`; five BFF-shaped fixtures | Private feeds | None |
| `apps/`, internal docs and handoffs, agent folders, release signing workflow | Company property or noise | New README, new CI |
| `keyring` dependency (used only by auth) | | Re-added in M6 for user-supplied API keys |

The full file-and-line list is `04b-strip-audit-full.md`.

## Target layout

```text
nikti/                      repo root (the local folder is still named fin-desk)
  src/                      React UI
    app/                    shell, routing between modules, command palette
    modules/                desk, threads, watchlist, company, claims, library, reports,
                            workflows, calls, graph, pilot, activity, settings, first-run
    ui/                     primitives restyled to tokens
    lib/                    ipc.ts (only file that calls invoke), pdf, paste, formatters
    store/                  zustand stores
    styles/                 tokens.css (generated), base.css
    brand.ts                the only place brand strings live on the UI side
  src-tauri/
    src/
      brand.rs              the only place brand strings live on the Rust side
      identity.rs           constant local identity
      egress/               single gate: allowlist, log, offline switch (wraps sources/http and llm/client)
      voice/                vad, stt, turn, tts (M7)
      capture/              system and microphone audio (M7)
      calls/                plans, sessions, sip, guard, consent (M7)
      pilot/                perceive, act, approvals, session (M8)
      mcp/                  rmcp client, server registry, consent (M8)
      workflows/            sentence steps on top of runtime/automation (M5)
      insights/             per-file figure and sentence (M4)
      ...                   existing modules kept: runtime, skills, coverage, documents, sources,
                            llm, opendata, models, index, checks, charts, playbooks, research,
                            library, graph, concepts
    assets/fonts/           IBM Plex Sans, Mono, Serif, Sans Arabic; Liberation Sans (with licences)
    migrations/             squashed baseline plus new numbered files
  packages/contracts/       generated; never edit by hand
  xtask/                    dev tasks
  site/                     landing page for GitHub Pages (M9)
  docs/                     user docs; docs/handoff is this brief
  design/                   tokens.json, screen exports
  scripts/                  verify-strip
```

## Decisions on the stack

| Layer | Choice | Fallback | Notes |
|---|---|---|---|
| Shell | Tauri 2 (source is on 2.11.5; 2.13.1 is current), React 19, Vite, TypeScript | | Upgrade Tauri in M1 only if the build is green first |
| Storage | rusqlite with bundled SQLite, FTS5, sqlite-vec | BLOB vectors with brute force in Rust | sqlite-vec is pre-1.0 and pinned; isolate it behind one module |
| Embeddings | Existing deterministic n-gram embedder | In-process `fastembed` with a small multilingual model, opt-in download | Keep the no-download default |
| Model access | Any OpenAI-compatible endpoint, probed (LM Studio, Ollama, llama-server) | No model | Default model id in code is `qwen/qwen3.5-9b`; keep it a setting. Ollama's default context is 4,096, so the probe must report that clearly |
| PDF | Existing `lopdf`, `hayro`, `pdfjs-dist` | `pdfium-render` for character boxes | Change only if citation boxes need it |
| OCR | Windows native OCR today | PP-OCR ONNX models through `ort` for all platforms (M4) | Tesseract as an optional download |
| XBRL | SEC company facts JSON (existing) | Arelle CLI as an optional tool | |
| Secrets | `keyring` for user-supplied API keys and SIP password | Session-only in memory | Never in SQLite or config files |
| Speech to text | `sherpa-onnx` crate with Whisper (multilingual) and Moonshine (English streaming) | `transcribe-rs` | Models downloaded on first use with the licence shown |
| Turn taking | Silero VAD plus Smart Turn v3 (ONNX, BSD-2) | VAD-only with a silence timeout | |
| Text to speech | Kokoro (Apache-2.0) through ONNX | Kyutai Pocket TTS | No voice cloning |
| Audio capture | WASAPI loopback on Windows, ScreenCaptureKit on macOS, PipeWire on Linux through one cross-platform crate | `cpal` for microphone only | |
| SIP | `baresip` as a sidecar controlled over its TCP JSON interface (BSD-3) | `rsipstack` (MIT, signalling only) plus own RTP | PJSIP is GPL or commercial: do not use |
| Screen agent | In-app Rust agent: `uiautomation` (Windows accessibility tree), native OCR, `enigo` (input), `xcap` (capture) | External agent over MCP | Windows first |
| Browser tasks | Playwright MCP (Apache-2.0) through an MCP client | In-app agent on the user's browser | Needs Node 18+; isolated profile |
| MCP | `rmcp` client over child-process stdio | None | Consent per server, pinned command, per-server allowlist |
| Updates | None in M0 to M8. In M9 a manual "Check for updates" that reads GitHub Releases through the egress gate | Manual download | |
| Licence | Apache-2.0 with DCO (Decision D2, owner to confirm) | MPL-2.0 | Run `cargo deny check licenses` and an npm licence check in M0 and M9 |

Components to avoid because of their licences: PJSIP (GPL), Piper's maintained engine (GPL-3), XTTS-v2 and other non-commercial voices, Surya and Marker weights (revenue cap), PyMuPDF (AGPL), Skyvern (AGPL), FreeSWITCH `mod_audio_stream` community edition (AGPL), OpenSanctions data (CC BY-NC), `tauri-plugin-llm` (PolyForm Noncommercial).

## The egress gate

Today two things reach the network: `sources/http.rs` (public data, with allowlist and `fetch_log`) and `llm/client.rs` (model calls, logged in `egress_log`). After M0 nothing else does. M6 unifies them:

- One `egress::Gate` owns: the offline switch, the allowlist (per host, each tied to a source, a model endpoint, a SIP provider or an MCP server), and one log table with a `kind` column (`public_data`, `model`, `sip`, `mcp`, `update`).
- Every `reqwest` client in the crate is built by the gate. A unit test greps the crate for `reqwest::Client::builder` outside `egress/` and fails if it finds one.
- Loopback and private-network model endpoints are allowed by default. A public model endpoint is refused unless the user adds the host in Settings with a typed confirmation.
- Refused requests are logged with the reason and shown in red in the log.
- The Saudi government discovery loop and pack refresh start only when their pack is switched on. Nothing is fetched at launch before first run completes.
- SEC EDGAR needs a contact address in the User-Agent. Ask for it once in Sources set-up, store it locally, send it only to `sec.gov`. Default User-Agent for other sources: `<AppName>/<version> (+<repo URL>)`. Never an author email.

## Data model

M0 squashes the 57 migrations into one baseline without the Lameh account tables (`thread_account_documents`, `view_analysis_cache`, `view_analysis_catalog`, `documents.remote_file_key`) and without the `lameh_bff` default. This is safe only because there is no installed base. After the squash, migrations are append-only again.

New tables by milestone (names are the contract; add columns as needed):

| Milestone | Tables |
|---|---|
| M3 | `claim_tracking` (forecast claims and their re-check dates); `claim_sources_person` (answers from calls) |
| M4 | `file_insights` (document, page, figure, sentence, kind, verified flag); `watched_folders`; `import_receipts` |
| M5 | `workflows`, `workflow_versions`, `workflow_steps` (verb, sentence, params, permission), `workflow_runs`, `workflow_run_steps`; `sanction_match_reviews` |
| M6 | `egress_log` gains `kind`, `bytes_sent`, `bytes_received`, `blocked_reason`; `egress_allowlist`; `source_keys` (reference to keychain entries, never the key) |
| M7 | `calls` (kind: listen, copilot, agent; status; line; started, ended), `call_questions`, `call_turns` (speaker, start ms, end ms, text), `call_events` (consent, decline, takeover, dtmf), `call_recordings` (path, sha256, consent turn id), `call_rules` (jurisdiction, recording rule, hours) |
| M8 | `pilot_sessions`, `pilot_steps` (observation hash, action, target, result), `pilot_approvals` (scope: once or site, decision, time), `pilot_permissions`, `mcp_servers` |

All new history tables follow the existing append-only pattern (triggers that forbid update and delete where the source does).

## Commands

Keep the rule that `src/lib/ipc.ts` is the only caller of `invoke` and that every command has generated types. New command groups:

- `desk_changes_since(last_open)`; `activity_list(filter)`.
- Claims: reuse `run_check_suite`, `list_check_results`, `list_disagreements`, `resolve_disagreement`, `trace_value`, `citation_details`, `source_matrix`, `freshness_map`; add `claims_list(filter)`, `claim_detail(id)`, `claim_decide(id, verdict, note)`.
- Company: `company_overview(id, period, currency, peers)`, `company_filing_diff(id)`, `explain_value(fact_id)`.
- Library: `insights_for(scope)`, `library_ask(question)`, `watch_folder_add/remove/list`, `import_receipt(id)`.
- Reports: existing artifact and document commands; add `export_evidence_bundle(artifact_id, path)`.
- Workflows: `workflow_draft(text)`, `workflow_get/save`, `workflow_rehearse(id, period)`, `workflow_turn_on/off`, `workflow_runs(id)`.
- Graph: `graph_lanes(entity_id, hops)`, existing edge review commands, `sanction_match_decide`.
- Egress: `egress_log(filter)`, `egress_allowlist_get/set`, `set_offline`, `save_egress_log`.
- Calls: `call_plan_create/update`, `call_approve(id)`, `call_start_listen(source)`, `call_start_copilot()`, `call_take_over(id)`, `call_say(id, text)`, `call_send_dtmf(id, digits)`, `call_hang_up(id)`, `call_get(id)`, events `call-turn`, `call-event`, `call-state`.
- Pilot: `pilot_start(goal)`, `pilot_approve(step_id, scope)`, `pilot_deny(step_id)`, `pilot_stop()`, `pilot_permissions_get/set`, events `pilot-step`, `pilot-approval-needed`, `pilot-state`.

## Tests and checks that must stay green

- `just test` (Vitest, `cargo test`), `just doctor`, `just gen-types` leaving no diff, `just eval never-stuck`.
- `scripts/verify-strip` returns nothing.
- New in M6: the egress unit test described above, and a test that launches with the offline switch on and asserts zero requests.
- New in M7: a call cannot start without an approval row; the first agent turn is the disclosure; recording never starts before a consent event where the rule requires consent.
- New in M8: Pilot refuses to act on a password field; a download step cannot run without an approval row; moving the mouse stops the session.
