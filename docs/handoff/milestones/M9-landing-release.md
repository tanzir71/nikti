# M9 · Landing page and release

**Outcome.** A landing page that matches the design and tells the truth about the build, installers for the three platforms, a licence, and notices. Publishing steps wait for the owner.

**Read first.** `07-landing.md`, `design/screens/landing-page.png`, Decisions D1 (name) and D2 (licence and permission to publish) in `PROGRESS.md`.

## Tasks

- **M9-T1 Name check before release.** The name is Nikti (D1). Before any public release, confirm `nikti` is still free on npm and crates.io, search for a new product of the same name, and write the result in `PROGRESS.md`. This is a clash check, not trademark clearance; a registry search is the owner's call. If D1 has changed by then: change `brand.rs`, `brand.ts`, `tauri.conf.json`, `Cargo.toml`, `package.json`, the icon, the rename map in `04-strip-list.md` and the repo name, and re-run every check.
- **M9-T2 Site.** Build `site/` as specified: static HTML and CSS from tokens, bundled fonts, real screenshots of the built app at 1440 × 900 (light), no outside requests. Check with the browser network panel: only same-origin requests.
- **M9-T3 Truth pass.** Go through "Claims the page must be able to back up" in `07-landing.md`; edit or remove every line the build does not support. Record what was changed in `PROGRESS.md`.
- **M9-T4 Licence and notices.** Only when D2 is confirmed: add `LICENSE` (Apache-2.0 unless D2 says otherwise), `NOTICE`, a DCO note in `CONTRIBUTING.md`, a short trademark note for the name and mark, and regenerate `THIRD-PARTY-NOTICES.md` from `cargo deny`/`cargo about` and an npm licence report. Include font licences and model licence pointers.
- **M9-T5 Builds.** GitHub Actions workflow that builds Windows (MSI and NSIS), macOS (universal DMG) and Linux (AppImage, deb) on tag, attaches SHA-256 checksums and an SBOM, and uploads to a draft release. Unsigned by default.
- **M9-T6 Signing (owner decision).** Document two routes and leave both switched off: Windows through SignPath Foundation (free for OSI-licensed projects with no commercial dual licence) or a paid certificate; macOS through an Apple Developer ID and notarisation. Explain in the README what users see with unsigned builds (SmartScreen, Gatekeeper) and how to verify checksums.
- **M9-T7 Update check.** A manual "Check for updates" in Settings that reads the latest release tag through the egress gate (kind `update`, host `api.github.com`, off by default). No background checks.
- **M9-T8 Docs.** README with what it is, set-up in three steps, sources and keys, the privacy model, calls and consent, Pilot permissions, building from source. A `SECURITY.md` with how to report a problem.
- **M9-T9 Release checklist** in `docs/RELEASE.md`: version bump, changelog, `verify-strip`, tests, offline test, build, checksums, draft release.

## Owner-only steps (do not do these; list them as ready in `PROGRESS.md`)

- Making the repository public.
- Enabling GitHub Pages for `site/`.
- Publishing a release.
- Applying for signing.
- Any post or announcement.

## Milestone checks

1. The site matches `landing-page.png` at 1440 and reads well at 390; it makes no outside request.
2. Every statement on the page is true of the tagged build.
3. Installers build on all three platforms from a clean checkout; checksums and SBOM are attached to a draft release.
4. `scripts/verify-strip` prints nothing. Push.
