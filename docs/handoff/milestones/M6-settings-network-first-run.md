# M6 · Settings, network, first run

**Outcome.** A new user picks a folder, a model and sources with no account, and can see and control every request the app makes.

**Read first.** `03-architecture.md` (The egress gate), `design/screens/10-settings-this-device.png`, `11-first-run.png`. In the source: `sources/http.rs`, `sources/registry.rs` (`allowed_hosts`), `llm/client.rs`, `llm/policy.rs`, `llm/preflight.rs`, `index/stores.rs`, the existing Sources view and model configuration dialog.

## Tasks

- **M6-T1 Egress gate.** Create `egress/` owning the offline switch, the allowlist and one log. Route `sources/http.rs` and `llm/client.rs` through it. Add `kind`, `bytes_sent`, `bytes_received`, `blocked_reason` to the log. Add the test that fails if any `reqwest::Client` is built outside `egress/`.
- **M6-T2 Allowlist model.** `egress_allowlist` rows: host pattern, kind, the source or feature that owns it, enabled. Seeded from the existing source registry. Loopback and private-network ranges are always allowed for kind `model`. A public model host needs an explicit add with a typed confirmation of the host name.
- **M6-T3 Workspace folder.** Make the data location a user choice: database files, documents, recordings, reports and downloaded models live under one folder. Move from the OS app-data default with a copy-then-switch routine. "Back up now" writes a consistent copy using SQLite's backup API; "Export everything" writes documents, reports and JSON dumps of the tables.
- **M6-T4 First run.** Three cards as designed: Workspace folder; Model (probe LM Studio at `127.0.0.1:1234`, Ollama at `127.0.0.1:11434`, a custom address field, and "No model"; show the probe results and warn when the context length is below 8,192, which is Ollama's default case); Public sources (the packs from `01-product.md`, with "Stay fully offline"). "Open the sample workspace" and "Start". Nothing is fetched before Start.
- **M6-T5 SEC contact.** When Company filings is switched on, ask once for the contact address the SEC requires in the User-Agent, explain why, store it locally, send it only to `sec.gov` hosts.
- **M6-T6 Settings shell.** Left nav: This device, Models, Voice, Sources, Network, Pilot, Calls, Workspace and backup, Appearance, About and licences.
- **M6-T7 This device.** Three summary cards (Workspace, Model, Voice) and the Network card with the allowlist on the left and the log on the right, as designed. Footer line computed from the log: "No request today carried a document, a prompt or your holdings." Show it only when the log proves it (public-data requests carry no body beyond query terms; model calls went to loopback); otherwise list what was sent and where.
- **M6-T8 Sources.** Per-source rows grouped by pack with toggle, what is sent (for example "company identifiers", "company names as search terms"), licence note, last fetch, and a "Fetch now" action. Free-key sources (FRED, UK Companies House, EDINET, Alpha Vantage): add `keyring` back, store the key in the OS keychain, reference it from `source_keys`, never write it to SQLite, logs or exports.
- **M6-T9 Models.** The existing probe and configuration, restyled, with a clear table of what works with and without a model (25 of 60 skills run without one; show the real counts).
- **M6-T10 Voice.** Placeholders for the M7 components with their download size and licence, and a microphone test. No downloads until the user asks.
- **M6-T11 Appearance and About.** Theme, density (keep one density for now), licences (`THIRD-PARTY-NOTICES.md`), version, a manual "Check for updates" row that is disabled until M9.
- **M6-T12 Offline test.** An integration test that starts the app with the offline switch on, runs a sweep, a question and a report on the sample workspace, and asserts the egress log has zero outbound rows.

## Milestone checks

1. Fresh profile: first run completes with "No model" and "Stay fully offline", and the sample workspace is usable.
2. Switch Company filings on, run a sweep: every request is in the log with host, reason, bytes; a request to a host not on the list is refused and shown in red.
3. Point the model at a public host without confirmation: refused. With confirmation: allowed and logged as kind `model`, tier cloud.
4. Move the workspace folder; restart; everything is found.
5. `M6-T1` and `M6-T12` tests pass. `scripts/verify-strip` prints nothing. Compare with the two screens. Push.
