# Repo login, credential, private-server and brand strip audit (local clone of tanzir71/lameh-desktop)

Scope: read-only audit of `/home/claude/lameh-desktop` (2,533 tracked files, 1 commit). Every source below is a local path, written `path:line`. No secret value is reproduced; shapes only. Actions: DELETE / REPLACE WITH / RENAME / KEEP.

## 1. Authentication: where is Clerk used, and what replaces it?

### Takeaway
There is no `@clerk/*` import and no publishable key anywhere in the desktop app. Sign-in is a hand-written Rust client for the Clerk Frontend API at `clerk.lameh.ai` (`src-tauri/src/auth/mod.rs`, 886 lines), five Tauri commands, one dialog and a sidebar block. Delete all of it and substitute one constant local identity.

### Cited Findings

| File | Lines | What is there | Action |
|---|---|---|---|
| `src-tauri/src/auth/mod.rs` | 1-886 | L16 Clerk host, L17 API version, L18-19 keyring service `ai.lameh.desktop` / user `clerk-native-client-token`, L151-218 `email_code` send/verify (strategy at L161, L205), L220 `refresh_session`, L304-330 session touch + token mint, L433-468 `upstream_token` via `/tokens/custom-token` (L453), L470 `identity`, L475 `sign_out`, L682-745 JWT expiry and `org_id` claim parsing | DELETE module. REPLACE WITH a small `identity.rs` returning `user_id: "local-user"`, `org_id: "local"` (the literals already used at `src-tauri/src/runtime/automation.rs:550-551`) |
| `src-tauri/Cargo.toml` | 17, 27 | `keyring` is referenced only in `auth/mod.rs`; `base64` in `auth/mod.rs` and `examples/integrity_ui_fixture.rs` | DELETE `keyring`; move `base64` to dev-dependencies, or drop it if that example (which feeds `dev/`) is deleted |
| `src-tauri/src/lib.rs` | 50-52, 107-111, 585-589 | `AppState.auth/bff/bff_error`, construction, handler registration | DELETE |
| `src-tauri/src/commands.rs` | 13, 215-273 | `auth_status`, `send_clerk_email_code`, `verify_clerk_email_code`, `refresh_clerk_session`, `sign_out` | DELETE |
| `src-tauri/src/commands.rs` | 44, 335, 496, 674, 1893, 4612, 4649, 4716 | `signed_in` computed from auth and threaded into readiness, ideas, open-data fetch, terminal | DELETE the parameter end to end (`runtime/terminal.rs:681-896`, `runtime/ideas.rs`, `runtime/readiness.rs`, `opendata/mod.rs`) |
| `src-tauri/src/commands.rs`, `commands/integrity.rs` | 4749, 4814, 5588; 246, 313 | `.identity()` required for evidence export, edge-review decisions and report receipts | REPLACE WITH local identity (otherwise these features fail when signed out) |
| `src-tauri/src/opendata/mod.rs`, `runtime/follow_ups/templates.rs`, `runtime/ideas.rs`, `runtime/discovery.rs` | 63, 232-234; 41-43; 522, 2193; 46 | `NextAction::SignIn`, "Sign in for account data", signed-out notices | DELETE variant and copy |
| `src/components/dialogs/auth-dialog.tsx` | 1-77 | Email + 6-digit code dialog; L69 shows "Production · clerk.lameh.ai" | DELETE |
| `src/features/auth/auth-strip.tsx` | 1-48 | Dead component (no importer found) | DELETE |
| `src/lib/ipc.ts` | 10, 139, 1178-1208 | `getAuthStatus`, `sendClerkEmailCode`, `verifyClerkEmailCode`, `refreshClerkSession`, `signOut`, `onAuthStatusChanged` | DELETE |
| `src/components/shell/app-shell.tsx` | 63, 108, 139, 152, 179, 198-199, 217, 232-233, 278, 286, 393, 466, 476, 595-656, 662-676, 1035-1046, 1672-1677, 1825-1831, 1862-1868, 2613-2644, 2818, 2999, 3066-3145 | Auth state, 45-second Clerk refresh timer (L662-676), `SidebarAuth` account/avatar block, "Account" availability chip | DELETE; leave the sidebar slot empty or show a plain "Local workspace" label |
| `src/features/threads/use-workbench.ts`, `start-screen.tsx`, `src/features/readiness/readiness-checklist.tsx`, `src/ui/gap-card.tsx`, `src/components/follow-ups/follow-up-bar.tsx`, `src/ui/source-badge.tsx` | 4-12, 43, 52, 131, 149, 552, 579, 594; 2-13, 34-35; 16; 26, 38; 207; 9 | Auth props, "Organization connection" row, `lameh-open-auth` event, "Lameh account" badge | DELETE |
| `src/styles.css` | (42 auth/account hits) | `.auth-dialog*` is the shared modal shell for 7 other dialogs (skills, peer picker, ideas, LLM config, report) | RENAME to `.dialog*`; DELETE `.auth-strip*`, `.rail-account*`, `.rail-sign-in` |
| `packages/contracts/src/AuthState.ts`, `AuthStatus.ts`, `index.ts` | all | ts-rs output | DELETE by regenerating (`gen:types`), never by hand |
| `src/components/shell/workspace-switch.test.tsx:33`, `start-screen-idea.test.tsx`, `src/features/threads/use-workbench.test.tsx`, `src/components/start/start-screen.stories.tsx` | - | Auth mocks | Update |
| `xtask/src/main.rs` | 433-445 | Doctor checks `LAMEH_CLERK_AUTHORIZE_URL`, `LAMEH_CLERK_TOKEN_URL`, `LAMEH_CLERK_CLIENT_ID`, `LAMEH_DESKTOP_BFF_URL` | DELETE block |

- README says sign-in "uses the public `pk_live` key"; no such literal exists in any tracked file. The Rust client talks to the Clerk host directly. — `README.md` (First run section); pattern scan of all tracked files.
- Size of the removal: `signed_in|signedIn|SignedIn` appears 120 times in 24 files; `NextAction::SignIn`/`"sign_in"` 13 times in 11 files.

### Inferences
- The app already degrades without a backend (`bff: Option<…>`, "cached and imported data remain available" at `commands.rs:4982`), so removal is subtraction, not redesign.

### Gaps
- The removal was not compiled; unused-import and dead-code fallout in callers of the `signed_in` parameter is unmeasured.

## 2. Private servers: hosts, env vars, client modules, dependent features

### Takeaway
Three Lameh hosts are compiled into the binary as defaults, and one Google Cloud Storage pin exists for signed PDF downloads. The WebView CSP is already fully local; all remote traffic originates in Rust. About 7,000 lines of Rust (`api/`, `runtime/sync.rs`, `adapters/`) exist only to talk to the BFF and bridge.

### Cited Findings

| Host / variable | Locations | Action |
|---|---|---|
| `core.lameh.ai` (default BFF) | `src-tauri/src/api/client.rs:18`; `.env.desktop.example:3`; test at `src-tauri/src/runtime/trends.rs:1446,1454` | DELETE |
| `lameh-desktop-bridge.vercel.app` | `src-tauri/src/api/client.rs:19`; `.env.desktop.example:7`; `README.md` | DELETE |
| `clerk.lameh.ai` | `src-tauri/src/auth/mod.rs:16`; `src/components/dialogs/auth-dialog.tsx:69`; `.env.desktop.example:2` | DELETE |
| `app.lameh.ai` | tests only: `api/client.rs:562-568`, `api/endpoints.rs:321-436` | DELETE with module |
| `storage.googleapis.com` pin | `api/client.rs:456-475` | DELETE |
| `dev.lameh.ai`; `frontend-tanzir71s-projects.vercel.app` | `apps/web` (2 files); `APPROVED_GRAPH_UI_REFINEMENTS.md:114` | Gone with directory/file deletes |
| `LAMEH_DESKTOP_BFF_URL` | `api/client.rs:57-63` (runtime `env::var` and compile-time `option_env!`), `commands.rs:4982`, `runtime/readiness.rs:127,136`, `xtask/src/main.rs:438` | DELETE |
| `LAMEH_DESKTOP_ANALYSIS_BRIDGE_URL`, `LAMEH_DESKTOP_ORGANIZATION_ID` | `api/client.rs:66-68`, `71-73`; cookie `organizationId=` at L515-516 | DELETE |
| CSP | `src-tauri/tauri.conf.json:28`: `connect-src 'self' ipc: http://ipc.localhost`, no remote host | KEEP |
| Capabilities | `src-tauri/capabilities/default.json:6` (`core:default` only; L4 description names Lameh) | KEEP, reword L4 |

BFF routes (all under `/api/desktop/…`, `api/endpoints.rs:13-262`): blob sign; orchestrator company, company-documents, preview-url, bounding-boxes (+metadata, search), fs-analysis, board-analysis (+merge), job_status; borrower companies/docs/tadawul companies; tadawul announcements, second-parties, company search, sectors; tender-by-company-name; bankruptcy announcements.

| BFF-only code | Size | Action |
|---|---|---|
| `src-tauri/src/api/{mod,client,endpoints}.rs` | 5 + 640 + 439 lines | DELETE |
| `src-tauri/src/runtime/sync.rs` | 3,940 lines (`sync_portfolio` L66, `matching_account_documents` L1506, `read_account_document_pdf` L1617, `seed/sync_view_analysis_catalog` L1686/L1795, `ensure_query_view_analysis` L1931) | DELETE |
| `src-tauri/src/adapters/*` (7 parsers + `conformance.rs`) | 1,804 lines | DELETE; first move `DerivedFact` and `AdapterCoverage` (used at `runtime/workbook.rs:1037`, `models/store.rs:124`) into `models/` |
| `src-tauri/src/runtime/trends.rs` | L8, L587 onward `refresh_disclosures`, test L1440-1458 | DELETE that function; keep GDELT/Wikimedia trends |
| `src-tauri/src/runtime/pdf.rs` | L11, L222, L481-540 `read_or_fetch` blob-sign branch | REPLACE WITH local `read_bytes` only |
| `src-tauri/src/runtime/run_integrity.rs` | L201, L218 | Remove `bff` argument |
| `src-tauri/src/commands.rs` | 496-510, 3858-3886, 4966-4996, 4998-5070, 5420-5425, 5444, 5475-5505 | DELETE (`sync_portfolio_sources`, `start_view_analysis_catalog_sync`, `matching_account_documents`, `read_account_document_pdf`) |
| `src-tauri/src/lib.rs` | 145, 565-566, 580-581 | DELETE |
| `src-tauri/src/sources/registry.rs` | 130-165 (sources `lameh_bff`, `tadawul`, `tender`, `bankruptcy`, credentials `organization_session`), 424-428 ("Lameh account terms") | DELETE entries |
| `src-tauri/migrations/0024_thread_account_documents.sql`, `0025_view_analysis_cache.sql`, `0026_view_analysis_catalog.sql`; `index/schema.rs:64`; `index/database.rs:545` | - | See section 5 (needs care) |
| `src/lib/ipc.ts` 1022, 1027, 1145-1160; `app-shell.tsx` 170, 190, 203, 337-340, 448-453, 488-547, 698-759, 1225-1230, 1461-1469 | - | DELETE |
| `.github/workflows/desktop-ci.yml:54-58`; `xtask/src/main.rs:335-361` | BFF-boundary tests run inside `apps/web` | DELETE steps |

| Feature | Depends on | Cleanest local outcome |
|---|---|---|
| View Analysis (structured financials) | Bridge `/api/analysis/view/{company}` and XLSX export; parser `runtime/workbook.rs:84-780` reads sheet "Template S" | REMOVE sync and the Template S parser. KEEP `parse_portfolio` (L781), `persist_portfolio`, `export_findings`: user-supplied XLSX remains the local path |
| Account documents / thread account documents | company-documents + blob sign + GCS | REMOVE; local PDF import already exists (`local_pdf` source) |
| Account company universe | borrower/companies | Bundled Wikidata universe plus workbook import |
| Disclosure trends, second parties | tadawul announcements | REMOVE |
| Tenders, bankruptcy | tender/bankruptcy routes | REMOVE; the public Etimad connector (`sources/connectors/etimad.rs`) stays |
| Board analysis, related parties | orchestrator analysis | REMOVE adapters; keep graph/edge model fed by local documents |
| Bounding-box citations | orchestrator bounding-boxes | Local PDF text and OCR spans (`migrations/0031_ocr_spans.sql`) |

### Inferences
- `EvidenceKind "view_analysis"`, `SourceKind "view_analysis_cache" | "backend_record"` (`packages/contracts/src/EvidenceKind.ts`, `SourceKind.ts`) and `backend_record_id` (284 uses, 88 files) carry backend vocabulary. Removing the two kinds is necessary; renaming `backend_record_id` is cosmetic and can wait.

### Gaps
- `runtime/workbook.rs` has 87 View Analysis references and `runtime/threads.rs` 25; the exact cut line between generic workbook code and Lameh's export format was not traced.

## 3. Whole directories and root files: keep, delete or rewrite

### Takeaway
Only `src/`, `src-tauri/`, `packages/contracts/`, `xtask/`, `.cargo/`, `.storybook/` and root build config belong in the new repo. One trap: Rust embeds fonts from `apps/web`, so deleting that directory breaks the build until fonts are relocated.

### Cited Findings

| Path | Tracked | Verdict | Reason |
|---|---|---|---|
| `apps/web/` | 1,383 files, ~14.6 MB | DELETE | Lameh's Next.js product: Clerk, Sentry, PostHog, SendGrid, GCS, Vendo; 24 API route groups |
| `apps/desktop-bridge/` | 11 | DELETE | Server-side Vercel proxy for View Analysis |
| `lameh-design-system/` | 4 (6.9 MB) | DELETE | Company design system |
| `knowledge-graph/` | 6 PNG (3.5 MB) | DELETE | Company product screenshots |
| `design/tokens.json` | 1 | KEEP, review | Source for `src/styles/tokens.css:1` ("Generated from design/tokens.json") |
| `dev/` | 4 | DELETE | Preview harness; `integrity-fixture.json` is 150 KB with a 35 KB opaque blob at L712 |
| `docs/` | 8 | DELETE; write new | Internal guide names staff emails (`engineering-codebase-guide.html:973-974`); ADRs 0001/0002 are reusable if reworded |
| `.agents/` | 62 | DELETE | Third-party agent skill copies; 3 files name the author |
| `.cursor/` | 5 | DELETE | Includes tracked `debug.log` (173 KB) |
| `.commandcode/` | 1 | DELETE | `taste/taste.md:67-70` holds company and personal emails |
| `.vscode/launch.json` | 1 | DELETE | "Attach to Next.js" only |
| `.storybook/` | 3 | KEEP | Rename background `lameh` (`preview.tsx:8`); update `tauri-mock.ts` |
| `.github/workflows/desktop-release.yml` | 1 | DELETE | Signing/notarisation tied to company certificates; 11 secrets (section 4) |
| `.github/workflows/desktop-ci.yml` | 1 | REWRITE | Drop L54-58 (`apps/web` steps) and the secret scan step tied to `X_API_KEY`/`CLERK_SECRET_KEY` |
| `CODEX_*.md` (3), `APPROVED_*.md` (3), `VENDO_CODEX_HANDOFF.md`, `BACKEND_DESKTOP_REQUIREMENTS.md`, `INTEGRITY_WORKBENCH_CODEX_HANDOFF.md`, `KNOWLEDGE_GRAPH_CODEX_HANDOFF.md`, `CHART_*.md` (2), `RECHARTS3_*.md`, `TANZIR_CHANGELOG.md`, `UI_REWORK_TRACKER.md`, `agents.md` | 16 files, ~11,600 lines | DELETE | Internal handoffs; 231 brand mentions; emails at `agents.md:82-85`, `APPROVED_GRAPH_UI_REFINEMENTS.md:92,435` |
| `README.md` | 72 lines | REWRITE | Describes production BFF, Clerk and bridge |
| `.env.example` | 56 lines | DELETE | Web app server variable names only |
| `.env.desktop.example` | 26 lines | REWRITE | Keep only renamed LLM lines |
| `pnpm-lock.yaml`, `src-tauri/Cargo.lock` | - | REGENERATE | Workspace shrinks; Cargo.lock L2836 names the package |

References that break when directories go:

| Reference | Fix |
|---|---|
| `src-tauri/src/skills/render/layout/font.rs:9,11,13,15`; `src-tauri/src/runtime/report.rs:619`; `src-tauri/src/runtime/docx/render.rs:15` — `include_bytes!` of `apps/web/public/standard_fonts/JannaLT-*.ttf` and `LiberationSans-*.ttf` | Hard build break. Move open fonts to `src-tauri/assets/fonts/` and repoint (see section 8) |
| `pnpm-workspace.yaml:2` (`apps/*`) | Remove line |
| `package.json:21-23` (`web:dev`, `web:build`, `web:test`) | Remove scripts |
| `tsconfig.json:25`, `vite.config.ts:31`, `vitest.config.ts` (`apps/**` exclude) | Remove entries (harmless if left) |
| `xtask/src/main.rs:335-361` | Remove two `apps/web` runs from `test` |
| `.npmrc` | Hoist patterns for heroui/redux/react-router serve only `apps/web`; trim |
| `.gitignore:15-17, 39, 48-50, 56-57, 70-71` | Remove Next.js, design-system, Vercel, Sentry, Clerk entries |

### Inferences
- `packages/contracts/src` (298 files) is generated from Rust (`.cargo/config.toml` `TS_RS_EXPORT_DIR`); keep the directory, regenerate after the strip.

### Gaps
- `apps/web` was judged at directory level only, as instructed.

## 4. Secrets and identifiers

### Takeaway
No live secret literal was found in tracked files. What leaks is identity: Lameh hosts, a staff email compiled into outbound User-Agent strings, personal emails in agent notes, and company certificate secret names in CI.

### Cited Findings
- Literal scan (pk_/sk_ live and test keys, PEM private keys, AWS, Google API, GitHub, Slack, Anthropic, OpenRouter, PostHog, SendGrid, JWT, Sentry DSN, Vercel `prj_`/`team_`, Clerk `org_`/`user_`, webhook secrets) returned 8 hits, all PEM header template strings wrapping env variables, value [redacted]/none embedded: `apps/web/src/app/api/gcs/_lib/signing.ts:7,13`, `gcs/proxy/route.ts:10,13`, `gcs/metadata/route.ts:10,13`, `gcs/cors/route.ts:10,13`.
- No GA ID, Sentry DSN, PostHog key, org ID or Vercel project ID literal found in `apps/`, root Markdown or `docs/`.

| Variable or pattern name | Location | Note |
|---|---|---|
| `X_API_KEY`, `CLERK_SECRET_KEY` | `.env.example:17,20` (empty); `xtask/src/main.rs:767` (forbidden-string artifact scan) | Names only; delete scan or repurpose |
| `NEXT_PUBLIC_CLERK_PUBLISHABLE_KEY`, `NEXT_PUBLIC_ALLOWED_ORG_ID`, `NEXT_PUBLIC_GA_ID`, `NEXT_PUBLIC_SENTRY_DSN/_PROJECT/_ORG`, `NEXT_PUBLIC_POSTHOG_KEY/_HOST`, `GOOGLE_CLIENT_EMAIL`, `GOOGLE_PRIVATE_KEY`, `SENDGRID_API_KEY`, `SENDGRID_FROM_EMAIL`, `GOOGLE_CLOUD_PROJECT_ID`, `GOOGLE_CLOUD_STORAGE_BUCKET`, `GOOGLE_APPLICATION_CREDENTIALS_JSON`, `GOOGLE_APPLICATION_EMAIL`, `VENDO_AWAY_TOKEN_SECRET`, `ANTHROPIC_API_KEY`, `NEXT_PUBLIC_KG_MAP_API_KEY` | `.env.example:19-56` | All empty; three non-secret values present (L16, L45, L51-53) |
| `LAMEH_DESKTOP_ORGANIZATION_ID`, `LAMEH_LLM_API_KEY`, `LAMEH_CLOUD_APPROVED_BY` | `.env.desktop.example:11,22,24` (commented) | Placeholder shapes (lower-case hyphenated words; an example-domain email), [redacted] |
| `LAMEH_OPENSANCTIONS_API_KEY` | `src-tauri/src/sources/connectors/opensanctions.rs:23,41`; `sources/coverage.rs:146` | User-supplied key name; RENAME |
| `WINDOWS_CERTIFICATE`, `_PASSWORD`, `_THUMBPRINT`, `WINDOWS_TIMESTAMP_URL`, `APPLE_CERTIFICATE`, `_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`, `MACOS_CI_KEYCHAIN_PASSWORD` | `.github/workflows/desktop-release.yml:46-49, 80-83, 108-111` | GitHub secret references only |

| Email (local part masked) | Location | Action |
|---|---|---|
| staff `@lameh.ai` | `src-tauri/Cargo.toml:5` (authors) | REPLACE. This value is compiled into outbound User-Agents via `CARGO_PKG_AUTHORS` at `sources/connectors/sec_edgar.rs:135-136`, `gdelt_doc.rs:67-68`, `wikimedia_pageviews.rs:129-130` |
| staff `@lameh.ai` | `xtask/src/main.rs:98` (Wikidata User-Agent) | REPLACE |
| test `@lameh.ai` | `src-tauri/src/auth/mod.rs:781,783` | Gone with module |
| `@lameh.ai` and personal `@gmail.com` | `.commandcode/taste/taste.md:67-70`; `agents.md:82-85`; `docs/CODEX_CHECKPOINT.md:64`; `docs/engineering-codebase-guide.html:973-974`; `APPROVED_GRAPH_UI_REFINEMENTS.md:92,435` | Gone with deletes |
| `@lameh.ai` / `@gmail.com` | 9 files in `apps/web` | Gone with delete |

- Repo-wide email domain counts: lameh.ai 23, example.com 6, gmail.com 4.
- Tracked `.cursor/debug.log`: 588 JSON lines of PDF-viewer scroll telemetry; zero hits for bearer, JWT, key, password, cookie, email or home-path patterns.

### Inferences
- The sole commit's author address is on the lameh.ai domain; a fresh repository needs a different commit identity.

### Gaps
- The 35 KB blob at `dev/integrity-fixture.json:712` was not decoded.
- Binary files (PNG, ICO, ICNS, the PDF fixture, the ZIP) were not scanned for embedded metadata.

## 5. Brand and naming

### Takeaway
"lameh" occurs 1,795 times in tracked files; 414 remain after the directory deletes (src-tauri 283, src 99, xtask 32). Most are mechanical; about ten identifiers are persisted or externally visible and must change together, once, before first release.

### Cited Findings

| Top-level | Occurrences | Files |
|---|---|---|
| `apps` | 759 | 119 |
| `src-tauri` | 283 | 78 |
| root files | 259 | 20 |
| `dev` | 211 | 3 |
| `src` | 99 | 28 |
| `.agents` | 59 | 59 |
| `docs` | 48 | 7 |
| `xtask`, `lameh-design-system` | 32 each | 1, 3 |
| `.commandcode`, `.github`, `.storybook` | 6, 5, 2 | 1 each |
| `packages` | 0 | - |

Mechanical renames:

| Item | Location |
|---|---|
| npm name `lameh-desktop` | `package.json:2` |
| Cargo package, description | `src-tauri/Cargo.toml:2,4` |
| Lib crate `lameh_desktop_lib` | `Cargo.toml:10`; `src-tauri/src/main.rs:4`; 38 uses across `src-tauri/src`, `tests/*` and `examples/*` |
| `productName`, window title, long description | `src-tauri/tauri.conf.json:3,17,48` |
| HTML title, meta description | `index.html:9,11` |
| UI copy "Lameh" (33) | `app-shell.tsx:1575,2902,2918,2980,2997`; `message-list.tsx:88,110`; `onboarding-dialog.tsx:62,110`; `skill-catalogue-dialog.tsx:42,44`; `composer.tsx:313`; `clarify-surface.tsx:26`; `interpretation-bar.tsx:14`; `start-screen.tsx:21`; `coverage-card.tsx:34`; `ipc.ts:1273`; `main.tsx:9` |
| Rust copy | `commands.rs:191,4872,4929`; `lib.rs:592`; `skills/registry.rs:61`; `skills/render/layout/chrome.rs:78`; `doc.rs:526`; `follow_ups/templates.rs:361`; `follow_ups/floor.rs:40,88`; `coverage/reachability.rs:158`; `runtime/discovery.rs:78`; `index/sample.rs:412`; PPTX theme "Lameh Print" `skills/render/pptx.rs:1011` (also 582, 992, 999) |
| Model persona "You are Lameh" | `src-tauri/src/llm/prompts.rs:31` |
| Window events `lameh-*` (15 names, ~60 uses) | `app-shell.tsx:466-484,1285`; `follow-up-bar.tsx`; `composer.tsx`; `gap-card.tsx` |
| Export file names | `commands.rs:192` (`lameh-inference-egress.json`), `4873` (`lameh-aliases.json`) |
| Test default `lameh_default` | `src-tauri/src/contracts.rs:429` and 4 tests |
| Icons | `src-tauri/icon-source.svg` (double-chevron mark on `#101214`) plus 52 generated files in `src-tauri/icons/` (17 desktop, 17 android, 18 ios): REPLACE source, regenerate |

Renames that need care:

| Identifier | Location | Why |
|---|---|---|
| Bundle identifier `ai.lameh.desktop` | `tauri.conf.json:5`; `xtask/src/main.rs:843,848,858`; keyring `auth/mod.rs:18` | Sets the app-data directory on every OS; xtask hard-codes the same path for `reset-db`/`reindex` |
| SQLite names `lameh.sqlite`, `lameh-sample.sqlite`, `lameh-sample-portfolio-v{n}.xlsx` | `index/stores.rs:21,23`; `index/sample.rs:415`; `xtask/src/main.rs:492`; tests in `index/database.rs`, `integrity_tests.rs` | Change with xtask in one commit |
| UI persistence key `lameh-desktop-ui-v2` | `src/store/ui-store.ts:117` | localStorage key |
| Embedding model id `lameh-local-ngram-768-v1` | `src-tauri/src/index/embedding.rs:14` | Stored beside vectors; change forces reindex |
| Receipt marker `LAMEH_RECEIPT_V2` | `src-tauri/src/runtime/receipt_binding.rs:5` | Embedded in generated documents for content-binding verification |
| Evidence link scheme `lameh://evidence` | `runtime/report.rs:748`; `skills/render/layout/doc.rs:1056`; `documents/compose/cite.rs:46`; `paint.rs:648` | Written into exported PDF/DOCX links |
| Source id `lameh_bff` (49 uses) | `sources/registry.rs:131`; `runtime/surveillance.rs:605`; `migrations/0014_fact_claims.sql:71`; `index/sample.rs:178`; 30+ test rows | Stored in rows and in migration SQL |
| Migrations 0024-0026 and `0010_document_remote_locator.sql` | `src-tauri/migrations/` | Ordered via `PRAGMA user_version`; drop or squash only because no installed base exists |
| LLM tool `lameh_preflight_ack`; cache keys `lameh_provider_preflight`, `lameh_tool_preflight` | `llm/preflight.rs:39,876,1332`; `llm/client.rs:1712-1725` | Protocol name sent to model endpoints |
| HTTP User-Agent `LamehDesktop/0.1 public-reference-client`, `Lameh-Desktop/…`; robots token `LamehDesktop`/`lamehdesktop` | `sources/http.rs:76,234`; `xtask/src/main.rs:98,657,1145,1674,1804`; `opendata/connectors/saudi/robots.rs:7-8,107`; `coverage/government.rs:645,650`; `gdelt_doc.rs`, `wikimedia_pageviews.rs`, `sec_edgar.rs` | What third-party sites see; robots matching depends on it |
| 29 `LAMEH_*` names | `llm/preflight.rs:1115-1223,1569-1615` (LLM_BASE_URL, LLM_MODEL, LLM_PROVIDER_LABEL, LLM_API_KEY, CLOUD_INFERENCE_ENABLED, CLOUD_CONFIDENTIAL_ENABLED, CLOUD_APPROVED_BY, OPENROUTER_PROVIDER, OPENROUTER_QUANTIZATION); `sources/connectors/etimad.rs:30-31,48` (ETIMAD_CSV_URL, ETIMAD_COLUMNS); `opensanctions.rs:22-23` (OPENSANCTIONS_LICENSE, _API_KEY); `sec_edgar.rs:132,141` (SEC_USER_AGENT); `xtask/src/main.rs:565,612,730,1484-1486` and tests (DOC_GALLERY, SAMPLE_DATA, EVAL_RUNS, GEO_MOJ/HRSD/GOSI_RESOURCE, TEST_STARTER_ZIP, MIGRATION_FIXTURE); plus the 6 removed in sections 1-2 | Prefix rename across Rust, xtask, tests and docs together |

- Other internal names: "Vendo" 427 hits (root 347, apps 72; the 8 in `src-tauri` are false positives for "vendor"); "Codex" 34 (root 30, docs 3); author first name in `Cargo.toml:5`, `xtask/src/main.rs:98` and deleted files; "Fahed" 0; "Specula" 0 (two hits are the word "speculative"). No `LamehPanel`-style type names and no brand-named CSS classes or tokens exist.

### Inferences
- `LAMEH_CLOUD_APPROVED_BY` and the "org-approved" cloud policy (`OrgCloudPolicy`, `llm/policy.rs:70-123`) encode company governance; a single-user app can reduce this to a plain user opt-in.

### Gaps
- Whether the icon mark is Lameh's registered logo cannot be confirmed from the repo; treat it as brand and replace.

## 6. Region-specific data

### Takeaway
All bundled Saudi data traces to public sources and can ship as an optional public-data pack. The five BFF-shaped fixtures hold invented companies but mirror Lameh's private API schemas; remove them with the adapters.

### Cited Findings

| Asset | Provenance evidence | Verdict |
|---|---|---|
| `src-tauri/assets/universe/tadawul.json` (185 issuers; ids `WIKIDATA:Q…`) | Generated by `xtask universe` from `query.wikidata.org/sparql` (`xtask/src/main.rs:81-187`) | KEEP as optional pack |
| `xtask universe --account-json` | `xtask/src/main.rs:189-316` validates against a captured account response | DELETE option |
| `src-tauri/resources/saudi-starter-v2.zip` (737,799 bytes, 13 entries, 22 datasets) | `manifest.json` attributes each dataset to GASTAT via the DataSaudi API and bundles `gastat-reuse-policy.html`; built by `examples/acquire_saudi_starter.rs` | KEEP as optional pack; auto-installed at `lib.rs:153-159` |
| `src-tauri/fixtures/coverage/*` (13 files: cma, crsd, datasaudi, gastat, ia, kapsarc, odp, profiler, sama) | README: recorded-shape parser fixtures with no portfolio or authentication data; `profiler/periods-and-numbers.csv` is a 3-line number-format sample; `ia/reports.html` a one-line synthetic page | KEEP |
| `src-tauri/fixtures/public/*` (11), `fixtures/opendata/*` (5) | ECB, GLEIF, SEC, IMF, World Bank, OFAC, UN, Wikidata samples | KEEP |
| `fixtures/bankruptcy-by-company-v1.json`, `tenders-by-company-v1.json`, `board-analysis-company-v1.json`, `fs-related-parties-v2.json`, `announcement-second-parties-v1.json` | Names "Alpha"/"Beta"; fields such as `fs_analysis.metadata.organization_id`, `block_ref`, `polygon`, `second_parties_ar`; loaded only by `src/adapters/*` and `runtime/sync.rs:3565-3789` | DELETE |
| `src-tauri/sample/workspace.json` | "Example …" companies, `SAMPLE-` symbols; `xtask sample-data` checks names against Tadawul and GLEIF for non-collision | KEEP |
| Saudi code: `src-tauri/src/coverage/` (35 files), `opendata/manifests/saudi/` (7), `library/watchers/{crsd,ia,mep,sama_pubs,uqn}.rs`, `sources/connectors/etimad.rs`; tasks `saudi-verify`, `saudi-record`, `discover-archive`; scripts `package.json:16-17` | All hosts are government or open-data portals (section 7) | KEEP |

### Inferences
- Nothing bundled appears derived from Lameh's proprietary services; the proprietary part is the shape of the five fixtures above, not their contents.

### Gaps
- Redistribution terms of GASTAT/DataSaudi and the per-site robots/terms were not assessed; the bundled reuse-policy page needs a human read.
- `coverage/crsd/decision-2273.pdf` content was not opened.

## 7. Telemetry and egress

### Takeaway
The desktop app has no analytics, crash reporting or updater. It does make unprompted network calls at launch and on timers, and they pass through a per-connector host allowlist with logging.

### Cited Findings
- Zero hits for PostHog, Sentry, GA, Mixpanel, Segment, Datadog or `tauri_plugin_updater` in `src/`, `src-tauri/src`, `src-tauri/Cargo.toml`, `package.json`, `.storybook`, `index.html`. Sentry and PostHog exist only in `apps/web/package.json:71,113-114`.
- No CDN fonts: `src/styles.css:6` names Inter with system fallbacks and there is no `@font-face`. The pdf.js worker is bundled from the npm package (`src/lib/pdf.ts:1-8`).
- Unprompted calls: Clerk refresh every 45 s (`app-shell.tsx:662-676`) and automatic account sync (`app-shell.tsx:698-759`), both removed by the strip; government discovery loop every 60 s from launch (`lib.rs:162-175`); DataSaudi and pinned-dataset refresh at launch when not offline (`lib.rs:176-185`); pack refresh at launch (`lib.rs:189-210`); inference endpoint probe (`lib.rs:212` onward).
- Allowlist: `allowed_hosts` at `src-tauri/src/sources/registry.rs:353-383`; `host_allowed` L395-413 (also accepts hosts registered in the government coverage tables); enforced in `sources/http.rs:153-161` and on redirects L274-284, with public-DNS verification at L224-233 and a `fetch_log` row per request (L117). User-visible list via `list_public_egress` (`commands.rs:725`, `opendata/mod.rs:101,304`).
- LLM egress: `egress_log` table (`migrations/0001_initial.sql`, `0011_egress_attempts.sql`), written at `llm/client.rs:639-790`, summarised in `llm/audit.rs`. Loopback or private addresses are tier Local; anything else is Cloud and needs env opt-in (`llm/policy.rs:70-123`); the UI accepts only local or private endpoints (`llm/preflight.rs:1129`).
- Hosts allowed today: `api.worldbank.org`; `mof.gov.sa`; `api.datasaudi.sa`; `cma.gov.sa`; `stats.gov.sa`; `www.sama.gov.sa`; `misa.gov.sa`; `www.imf.org`, `api.imf.org`; `www.wikidata.org`, `query.wikidata.org`; `api.gdeltproject.org`; `wikimedia.org`; `api.gleif.org`; `data.sec.gov`, `www.sec.gov`; `data-api.ecb.europa.eu`, `www.ecb.europa.eu`; `sanctionslistservice.ofac.treas.gov`, `www.treasury.gov`; `scsanctions.un.org`, `main.un.org`; `*.etimad.sa`; `api.opensanctions.org`.
- The Lameh hosts and the GCS pin bypass this allowlist: `api/client.rs` and `auth/mod.rs` build their own `reqwest` clients.

### Inferences
- For a local-first release, default the public-data switch to offline and start the discovery loop only after explicit opt-in.

### Gaps
- Whether `coverage::government::run_session` checks the offline flag internally was not read.

## 8. Licensing

### Takeaway
There is no LICENSE file. One bundled font has no licence file and blocks open-sourcing as is. Dependencies all come from public registries with nothing vendored.

### Cited Findings
- No root `LICENSE`, `NOTICE` or third-party notices; the only licence file outside `apps/web` is `.agents/skills/frontend-design/LICENSE.txt`.
- Rust embeds `JannaLT-Regular.ttf` and `JannaLT-Bold.ttf` (see section 3). `apps/web/public/standard_fonts/` holds `LICENSE_FOXIT` and `LICENSE_LIBERATION` but no licence for Janna LT.
- `src-tauri/Cargo.lock`: 712 packages, 711 from the crates.io registry, no git or path sources. No `vendor/` or `third_party/` directories.
- Present in the lock and worth a licence review: `ring`, `aws-lc-rs`, `aws-lc-sys`, `cssparser`, `selectors`, `dtoa-short`, `option-ext`, `sqlite-vec` (pinned `=0.1.7-alpha.10`, `Cargo.toml:43`), `libsqlite3-sys` (bundled SQLite), `webkit2gtk`, `gtk`.
- Front end: `pdfjs-dist 6.2.108`, `recharts 3.10.1`, `lucide-react 1.28.0`, `react 19.2.8`, `zod`, `zustand`, `react-markdown`, `rehype-sanitize`, `remark-gfm`, `react-resizable-panels` (`package.json:26-42`).

### Inferences
- From general knowledge, not verified offline: Janna LT is a commercial Linotype/Monotype typeface. REPLACE WITH an OFL Arabic face (Noto Sans Arabic or IBM Plex Sans Arabic) and keep Liberation Sans with its licence text. Rendering goldens (`skills/render/layout/goldens/fragment_trees.json`) will need regenerating.
- From general knowledge: the listed npm packages are MIT, ISC or Apache-2.0 (pdf.js is Apache-2.0); `cssparser`, `selectors`, `dtoa-short` and `option-ext` are MPL-2.0 (file-level copyleft); `ring` and `aws-lc` carry ISC/OpenSSL-style terms. Nothing GPL, AGPL or non-commercial was recognised by name.

### Gaps
- No licence tool was run (no install or network allowed). Run `cargo deny check licenses` and an npm licence checker after the strip.

## 9. Git history and fresh export

### Takeaway
The clone has one commit authored from a lameh.ai address. Export the tree without `.git` and commit under a new identity.

### Cited Findings
- `git log`: 1 commit, 1 author, lameh.ai domain. `git status --ignored`: clean; no `.env.desktop`, `node_modules`, `target` or `dist` in the working tree.
- `.gitignore` (71 lines) covers `node_modules`, `/coverage`, `/storybook-static`, `.next`, `/out`, `/build`, `/dist`, `/src-tauri/target`, `**/target/`, `.DS_Store`, `*.pem`, debug logs, `.commandcode/*` (with `taste/taste.md` re-included at L34-36), `/lameh-design-system/Coded Components/`, `.env.desktop`, `.env*.local|development|uat|production`, `.vercel`, `*.tsbuildinfo`, `next-env.d.ts`, `.env.sentry-build-plugin`, `.pnpm-store/`, `.sisyphus`, `*.pdb`, `*.dSYM/`, `/src-tauri/gen/`, `/src-tauri/bindings/`, `/.clerk/`.
- Tracked although sensitive or noisy: `.cursor/debug.log`; `.commandcode/taste/taste.md` (emails); `agents.md`; `apps/web/.vendo/*` (7 files); `.env.example`; `dev/integrity-fixture.json`.
- `.gitattributes` routes `*.exe` through LFS; no `.exe` is tracked.

### Inferences
- Exclude from export: `.git/`, any `.env*` except a rewritten example, `target/`, `node_modules/`, `dist/`, `src-tauri/gen/`, `storybook-static/`, both lockfiles (regenerate), and every DELETE path in section 3.

### Gaps
- Git LFS state and any remote configuration were not inspected.

## 10. Recommended order of operations and verification

### Takeaway
Relocate fonts first, delete directories second, cut Rust third, cut the front end fourth, rename last, then regenerate generated files and run the greps.

### Cited Findings
Ordered steps (each maps to the sections above):
1. Copy the tree without `.git` into a new folder; set a non-Lameh git identity.
2. Add open fonts under `src-tauri/assets/fonts/`; repoint the six `include_bytes!` lines (section 3).
3. Delete directories and root files (section 3); fix `pnpm-workspace.yaml`, `package.json` scripts, `.npmrc`, `.gitignore`, xtask `test`, CI.
4. Rust: add local identity; delete `auth/`, `api/`, `adapters/` (after moving `DerivedFact`, `AdapterCoverage`), `runtime/sync.rs`; remove BFF branches in `commands.rs`, `lib.rs`, `trends.rs`, `pdf.rs`, `run_integrity.rs`; remove `signed_in` plumbing and `NextAction::SignIn`; drop the four private sources from `registry.rs`; delete the five BFF fixtures; remove `keyring`.
5. Database: drop or squash migrations 0024-0026 and the `lameh_bff` default in 0014; update `index/schema.rs` and `index/database.rs`.
6. Front end: delete auth dialog, auth strip, `SidebarAuth`, account-sync code and ipc wrappers; rename `.auth-dialog*`; fix tests and stories.
7. Rename: identifier, product name, crate and lib names, SQLite files, env prefix, events, User-Agents, receipt marker, link scheme, embedding id, tool names, copy; replace icons.
8. Regenerate `packages/contracts` (`gen:types`), `pnpm-lock.yaml`, `Cargo.lock`, rendering goldens; add LICENSE and third-party notices; rewrite README and `.env.desktop.example`.
9. Build, test, then run the greps; only then `git init` and push.

Verification greps (expected output: empty):

```bash
cd /path/to/new-repo
X='--exclude-dir=.git --exclude-dir=node_modules --exclude-dir=target --exclude-dir=dist --exclude-dir=gen'
grep -rIil $X 'lameh' .
grep -rnIiE $X 'clerk|pk_(live|test)_|sk_(live|test)_|custom-token|email_code|CLERK_SECRET_KEY|X_API_KEY' .
grep -rnIE $X 'vercel\.app|/api/desktop|desktop-bridge|BffClient|DesktopEndpoint|ApiError|bff_|_bff|BFF|storage\.googleapis\.com' .
grep -rnIE $X 'AuthManager|AuthStatus|AuthState|AuthIdentity|auth_status|\bsign_out\b|\bsignOut\b|\bsigned_in\b|\bsignedIn\b|SignedIn|NextAction::SignIn|\bsign_in\b|auth-dialog|auth-strip|rail-account|organization_session|organizationId|organization_selected|organizationSelected' .
grep -rnIE $X 'account_documents|AccountDocument|accountSync|accountData|account_tadawul|view_analysis|ViewAnalysis|View Analysis|view-analysis' .
grep -rnIE $X 'apps/web|apps/desktop-bridge|JannaLT|standard_fonts' .
grep -rnIE $X '\b[Vv]endo\b|vendoai|VENDO_|[Ss]entry|[Pp]ost[Hh]og|SENDGRID|GOOGLE_(PRIVATE_KEY|CLIENT_EMAIL|APPLICATION)|ANTHROPIC_API_KEY|NEXT_PUBLIC_' .
grep -rnIE $X '[A-Za-z0-9._%+-]+@(lameh\.ai|gmail\.com)' .
grep -rnIE $X 'BEGIN [A-Z ]*PRIVATE KEY|eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}\.|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,}|gh[pousr]_[A-Za-z0-9]{30,}' .
git ls-files | grep -iE '(^|/)\.env($|\.)|\.pem$|\.p12$|\.pfx$|debug\.log$|(^|/)\.(cursor|commandcode|agents|vercel|clerk|vendo|vscode)/' | grep -vE '^\.env\.desktop\.example$'
git log --format='%ae%n%ce' | sort -u | grep -i 'lameh'
ls -d apps lameh-design-system knowledge-graph dev .agents .cursor .commandcode .vscode 2>/dev/null
ls CODEX_*.md APPROVED_*.md VENDO_*.md BACKEND_*.md INTEGRITY_*.md KNOWLEDGE_*.md CHART_*.md RECHARTS3_*.md TANZIR_*.md UI_REWORK_*.md agents.md .env.example 2>/dev/null
```

### Inferences
- The first grep also covers both lockfiles, so it passes only after they are regenerated.
- The email grep will flag a new maintainer address if it uses gmail.com; adjust the pattern rather than ignore the hit.

### Gaps
- None of these steps was executed; build and test outcomes after the strip are unknown.
