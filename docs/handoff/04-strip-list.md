# 04 · Strip list (login, Lameh servers, brand)

This is the ordered procedure for M0. The evidence for every line (file paths and line numbers at commit `4870bda`) is in `04b-strip-audit-full.md`. Line numbers drift as you edit; search by the quoted identifier, not the number.

No live secret was found in tracked files. What must not travel is identity: Lameh hosts, a staff email compiled into outbound User-Agent strings, personal emails in agent notes, company certificate names in CI, the brand, and the git history.

## Before you start

- Work in `D:\claude-upgrade-26\fin-desk`. Clone the source somewhere else, for example `D:\claude-upgrade-26\_source\lameh-desktop`, and never run `git init` or add a remote inside that clone.
- Copy files, do not move the `.git` folder. The new repo starts with `git init` at step 9.
- Git identity for the new repo: a personal identity of the `tanzir71` GitHub account (its noreply address is fine). Never an `@lameh.ai` address.

## Rename map

Brand strings must end up in two files only: `src-tauri/src/brand.rs` and `src/brand.ts` (plus `tauri.conf.json`, `Cargo.toml`, `package.json`, which cannot import constants). The owner chose Nikti on 25 Dec 2026 (Decision D1). If the name ever changes again, change the map here first, then those files.

| Thing | Old | New |
|---|---|---|
| Product name, window title | Lameh Desktop | Nikti |
| npm package | `lameh-desktop` | `nikti` |
| Cargo package / lib crate | `lameh-desktop` / `lameh_desktop_lib` | `nikti` / `nikti_lib` |
| Bundle identifier | `ai.lameh.desktop` | `com.tanziro.nikti` |
| SQLite files | `lameh.sqlite`, `lameh-sample.sqlite`, `lameh-sample-portfolio-v{n}.xlsx` | `nikti.sqlite`, `nikti-sample.sqlite`, `nikti-sample-portfolio-v{n}.xlsx` |
| UI storage key | `lameh-desktop-ui-v2` | `nikti-ui-v1` |
| Embedding model id | `lameh-local-ngram-768-v1` | `local-ngram-768-v1` |
| Receipt marker | `LAMEH_RECEIPT_V2` | `NIKTI_RECEIPT_V1` |
| Evidence link scheme | `lameh://evidence` | `nikti://evidence` |
| Env prefix (29 names) | `LAMEH_*` | `NIKTI_*` |
| Window events (15 names) | `lameh-*` | `nikti-*` |
| LLM tool and cache keys | `lameh_preflight_ack`, `lameh_provider_preflight`, `lameh_tool_preflight` | `preflight_ack`, `provider_preflight`, `tool_preflight` |
| User-Agent, robots token | `LamehDesktop/0.1 …`, `lamehdesktop` | `Nikti/<version> (+<repo URL>)`, `nikti` |
| Model persona | "You are Lameh" | "You are the Nikti assistant" |
| Export file names | `lameh-inference-egress.json`, `lameh-aliases.json` | `nikti-egress.json`, `nikti-aliases.json` |
| Test default | `lameh_default` | `default_workspace` |
| PPTX theme | "Lameh Print" | "Nikti Print" |
| Icons | Double-chevron mark | New mark from Figma `Brand/Mark` (ink square, three bars) |

## Steps

1. **Copy the tree.** Copy only: `src/`, `src-tauri/` (without `target/`), `packages/contracts/`, `xtask/`, `.cargo/`, `.storybook/`, `design/tokens.json` (this handoff's `design/tokens.json` replaces it), `index.html`, `package.json`, `pnpm-workspace.yaml`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `justfile`, `rust-toolchain.toml`, `.node-version`, `.npmrc`, `.prettierrc`, `.prettierignore`, `.gitattributes`, `.gitignore`, `.github/workflows/desktop-ci.yml`. Do not copy lockfiles (they are regenerated), `apps/`, `lameh-design-system/`, `knowledge-graph/`, `dev/`, `docs/`, `.agents/`, `.cursor/`, `.commandcode/`, `.vscode/`, any root Markdown file, `.env.example`, `.env.desktop.example`, `.github/workflows/desktop-release.yml`.
2. **Fonts first (the build breaks otherwise).** Six `include_bytes!` lines point at `apps/web/public/standard_fonts/` (`src-tauri/src/skills/render/layout/font.rs`, `runtime/report.rs`, `runtime/docx/render.rs`). Put IBM Plex Sans Arabic (OFL) in place of Janna LT and keep Liberation Sans, both under `src-tauri/assets/fonts/` with their licence texts, and repoint the six lines. Regenerate the rendering goldens (`skills/render/layout/goldens/fragment_trees.json`).
3. **Fix references to deleted paths.** `pnpm-workspace.yaml` (`apps/*`), `package.json` scripts `web:dev`, `web:build`, `web:test`, `.npmrc` hoist patterns that served only the web app, `tsconfig.json`/`vite.config.ts`/`vitest.config.ts` `apps/**` excludes, `xtask/src/main.rs` test task (two `apps/web` runs) and doctor checks for `LAMEH_CLERK_*` and the BFF URL, `.github/workflows/desktop-ci.yml` web steps and the secret-name scan, `.gitignore` entries for Next.js, Vercel, Sentry, Clerk and the design system.
4. **Rust: identity.** Add `identity.rs` returning `user_id: "local-user"`, `org_id: "local"`. Point every `.identity()` caller at it (evidence export, edge-review decisions, report receipts in `commands.rs` and `commands/integrity.rs`).
5. **Rust: delete.** `auth/`; `api/`; `adapters/` after moving `DerivedFact` and `AdapterCoverage` into `models/`; `runtime/sync.rs`; the five auth commands and their registration; `sync_portfolio_sources`, `start_view_analysis_catalog_sync`, `matching_account_documents`, `read_account_document_pdf`; `refresh_disclosures` in `runtime/trends.rs`; the blob-sign branch of `read_or_fetch` in `runtime/pdf.rs`; the `bff` argument in `runtime/run_integrity.rs`; `AppState.auth/bff/bff_error`; sources `lameh_bff`, `tadawul`, `tender`, `bankruptcy` and the `organization_session` credential in `sources/registry.rs`; the "Template S" parser in `runtime/workbook.rs` (keep `parse_portfolio`, `persist_portfolio`, `export_findings`); the `--account-json` option of `xtask universe`; the five BFF-shaped fixtures in `src-tauri/fixtures/`; the `keyring` dependency.
6. **Rust: remove sign-in plumbing.** The `signed_in` parameter (about 120 occurrences in 24 files), `NextAction::SignIn`, "Sign in for account data" copy, `EvidenceKind "view_analysis"`, `SourceKind "view_analysis_cache" | "backend_record"`. Renaming `backend_record_id` is cosmetic; leave it.
7. **Database.** Squash to one baseline migration without `thread_account_documents`, `view_analysis_cache`, `view_analysis_catalog`, `documents.remote_file_key` and without the `lameh_bff` default in the claims table. Update `index/schema.rs` and `index/database.rs` (`CURRENT_VERSION`), and the reference store version.
8. **Front end.** Delete `components/dialogs/auth-dialog.tsx`, `features/auth/auth-strip.tsx`, the `SidebarAuth` block, the 45-second refresh timer and the automatic account sync in `app-shell.tsx`, the auth and account wrappers in `lib/ipc.ts`, auth props in `features/threads/use-workbench.ts`, `start-screen.tsx`, `readiness-checklist.tsx`, `gap-card.tsx`, `follow-up-bar.tsx`, `source-badge.tsx`. Rename CSS `.auth-dialog*` to `.dialog*` (seven other dialogs use it); delete `.auth-strip*`, `.rail-account*`, `.rail-sign-in`. Fix tests and stories that mock auth.
9. **Rename** using the map above. Replace `src-tauri/icon-source.svg` and regenerate `src-tauri/icons/`. Replace the author field in `src-tauri/Cargo.toml` (it is compiled into User-Agent strings through `CARGO_PKG_AUTHORS` in the SEC, GDELT and Wikimedia connectors) and the address in `xtask/src/main.rs`. Reword `capabilities/default.json` description.
10. **Regenerate.** `just gen-types` (contracts), `pnpm install` (lockfile), `cargo generate-lockfile` or a build (Cargo.lock), rendering goldens, sample data (`just sample-data`).
11. **Write.** New `README.md`, `.env.example` with only the renamed optional model variables, `LICENSE` only after Decision D2 is confirmed (until then a `LICENSE-PENDING.md` that says the licence is not yet chosen), `THIRD-PARTY-NOTICES.md` from `cargo deny` / `cargo about` and an npm licence checker.
12. **Verify.** `just doctor`, `just test`, `just build`, then `scripts/verify-strip.ps1` (or `.sh`). All greps must print nothing.
13. **First commit and push.** `git init`, set the identity, commit, `gh repo create tanzir71/nikti --private --source . --push`. Confirm on GitHub that the repo is private and has one commit.

## Things that need a second look

- **Defaults for unprompted network calls.** The source starts a government discovery loop every 60 seconds and refreshes packs at launch. In M0 put both behind the existing offline flag and default that flag to on. M6 gives the user the choice at first run.
- **Cloud inference policy.** `llm/policy.rs` encodes an organisation approval (`LAMEH_CLOUD_APPROVED_BY`). Reduce it to a plain per-host opt-in by the user; keep the default of local and private-network endpoints only.
- **Saudi data.** `assets/universe/tadawul.json`, `resources/saudi-starter-v2.zip` and `fixtures/coverage/*` come from public sources and stay, but the starter pack is no longer installed automatically at launch. The bundled GASTAT reuse policy page needs a human read before any public release.
- **`runtime/workbook.rs`.** The cut between generic workbook code and the Lameh export format was not traced during the audit. Read the file before cutting.
- **The 35 KB blob in `dev/integrity-fixture.json`** is not copied (the whole `dev/` folder is left behind).

## Verification

`scripts/verify-strip.sh` and `scripts/verify-strip.ps1` run the audit's greps. They must print nothing, both before the first push and before every later push. The first grep covers lockfiles, so it passes only after they are regenerated. If the maintainer's own address is a gmail.com one, adjust the email pattern in the script instead of ignoring a hit.
