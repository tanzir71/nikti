# M0 · Fork and strip

**Outcome.** The source code sits in this folder with no git history, no login, no Lameh servers and no Lameh brand. It builds, its tests pass, and it is pushed as one commit to a new private repo.

**Read first.** `HANDOFF.md`, `04-strip-list.md`, `04b-strip-audit-full.md`, the "What is removed" and "Known defects" parts of `03-architecture.md`.

**Do not** restyle, restructure or add features in this milestone. Subtraction and renaming only.

## Tasks

- **M0-T1 Clone the source outside this folder.** `git clone https://github.com/tanzir71/lameh-desktop D:\claude-upgrade-26\_source\lameh-desktop`. Record the commit hash in `PROGRESS.md`. If it is not `4870bda`, re-run the greps in `04b` before trusting line numbers.
- **M0-T2 Copy the allowed tree** into this folder (step 1 of the strip list). Keep `HANDOFF.md`, `PROGRESS.md`, `CLAUDE.md`, `AGENTS.md`, `docs/handoff/`, `design/`, `research/`, `scripts/` as they are.
- **M0-T3 Fonts.** Add IBM Plex Sans Arabic and Liberation Sans with licence texts under `src-tauri/assets/fonts/`; repoint the six `include_bytes!` lines. Check: `cargo check --manifest-path src-tauri/Cargo.toml` no longer fails on missing font paths.
- **M0-T4 Fix references to deleted paths** (step 3). Check: `pnpm install` succeeds; `cargo check` for `xtask` succeeds.
- **M0-T5 Local identity and Rust deletions** (steps 4 to 6). Work in this order so the crate compiles between steps: add `identity.rs`; move `DerivedFact` and `AdapterCoverage`; delete `adapters/`, `api/`, `auth/`, `runtime/sync.rs`; remove commands and registration; remove `signed_in` and `NextAction::SignIn`; remove the four private sources and five fixtures; remove `keyring`. Check after each: `cargo check`. Check at the end: `cargo test --manifest-path src-tauri/Cargo.toml` passes (delete or rewrite tests that only exercised removed code; do not weaken tests of kept code).
- **M0-T6 Default to quiet.** Put the government discovery loop, DataSaudi refresh, pack refresh and starter-pack auto-install behind the offline flag and default the flag to on. Reduce the cloud inference policy to a per-host user opt-in. Check: a unit test that constructs the app state with defaults and asserts no background fetch task is scheduled.
- **M0-T7 Database baseline.** Squash migrations to one baseline without the account tables and the `lameh_bff` default (step 7). Check: a fresh database opens at the new `CURRENT_VERSION`; the sample workspace loads; `cargo test` passes.
- **M0-T8 Front-end deletions** (step 8). Check: `pnpm test` passes; `pnpm build` passes; the app starts with `just dev` and shows the start screen with no sign-in control anywhere.
- **M0-T9 Rename and centralise brand** (step 9). Create `src-tauri/src/brand.rs` and `src/brand.ts` and route every product-name string, User-Agent, file name and event prefix through them. Replace icons from the Figma `Brand/Mark` (ink rounded square with three bars, the middle bar in the highlight colour). Check: `grep -rIl 'Nikti' src src-tauri/src` lists only the two brand files, `tauri.conf.json` and `index.html`.
- **M0-T10 Regenerate** contracts, lockfiles, goldens, sample data (step 10). Check: `just gen-types` leaves no diff on a second run.
- **M0-T11 Write** `README.md`, `.env.example`, `LICENSE-PENDING.md`, `THIRD-PARTY-NOTICES.md` (step 11). Run `cargo deny check licenses` and an npm licence checker; list anything that is not MIT, Apache-2.0, BSD, ISC, MPL-2.0, Unicode or zlib under "Blocked" in `PROGRESS.md`.
- **M0-T12 Fix the capability gap.** Add the dialog, fs and opener plugin permissions the UI actually uses to `src-tauri/capabilities/default.json`, scoped as narrowly as the calls allow. Check: opening a file picker, saving an export and opening a link work in `just dev`.
- **M0-T13 Verify.** `just doctor`; `just test`; `just build`; `pwsh scripts/verify-strip.ps1` prints nothing.
- **M0-T14 First commit and push.** `git init`; set a non-Lameh identity; one commit `M0: fork without history, remove login and private servers, rename`; `gh repo create tanzir71/nikti --private --source . --push`. Check: `gh repo view tanzir71/nikti --json visibility` says `PRIVATE`; `git rev-list --count HEAD` is 1; `verify-strip` still prints nothing.

## Milestone checks

1. `scripts/verify-strip` prints nothing.
2. `just test` and `just build` pass on Windows.
3. Launch with the offline flag on: the app starts, the sample workspace opens, a question gets a deterministic answer, a report renders.
4. The repo on GitHub is private, has one commit, and its author is not a Lameh address.

## If something does not fit

- A removed function turns out to be used by a kept feature: keep the feature working with local data, note the decision in `PROGRESS.md`, do not restore the network call.
- A test fails for a reason unrelated to the strip: record it under "Blocked" with the test name and continue.
- `gh` is not signed in: stop at M0-T13, record it under "Blocked", and continue with M1 locally. Pushing is the owner's step in that case.
